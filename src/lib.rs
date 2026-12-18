//! Password login for offline-mode servers. A player who joins is frozen (no moving, chat,
//! commands, blocks, items, damage) until `/register` or `/login`; who does not log in within
//! the timeout, or types the wrong password too often, is kicked. Accounts are keyed by the
//! lower-cased name and stored as Argon2 hashes in `plugins/soulshale-auth/accounts.txt`.

mod messages;
mod store;

use std::collections::HashMap;
use std::path::PathBuf;
use std::sync::{Arc, Mutex, MutexGuard, PoisonError};
use std::time::{Duration, Instant};

use soulshale_plugin::prelude::*;
use soulshale_plugin::scheduler::TaskId;
use soulshale_plugin::{Concurrent, Invocation, Sender};

use messages::{Messages, fill};

/// A player as the server identifies it.
type Id = (u64, u64);

fn id(uuid: Uuid) -> Id {
    (uuid.hi, uuid.lo)
}

#[derive(Debug)]
struct Settings {
    login_timeout: Duration,
    max_attempts: u32,
    session: Duration,
    min_len: usize,
    msg: &'static Messages,
}

impl Settings {
    fn read(config: &soulshale_plugin::Config) -> Settings {
        let int =
            |key: &str, default: i64, range: std::ops::RangeInclusive<i64>| match config.int(key) {
                Ok(v) if range.contains(&v) => v.unsigned_abs(),
                Ok(v) => {
                    soulshale_plugin::warn!("{key} = {v} is out of range, using {default}");
                    default.unsigned_abs()
                }
                Err(_) => default.unsigned_abs(),
            };
        let language = config.string_or("language", "en");
        let msg = messages::by_language(&language).unwrap_or_else(|| {
            soulshale_plugin::warn!("language = {language:?} is unknown, using en");
            &messages::EN
        });
        Settings {
            msg,
            login_timeout: Duration::from_secs(int("login-timeout", 60, 10..=600)),
            max_attempts: u32::try_from(int("max-attempts", 3, 1..=20)).unwrap_or(3),
            session: Duration::from_secs(60 * int("session-minutes", 10, 0..=1440)),
            min_len: usize::try_from(int("min-password-length", 4, 1..=64)).unwrap_or(4),
        }
    }
}

/// An online player.
#[derive(Debug)]
struct Online {
    name: String,
    /// Lower-cased name: the account's key.
    key: String,
    ip: String,
    authed: bool,
    deadline: Instant,
    attempts: u32,
    /// A password check is running off the tick.
    busy: bool,
}

#[derive(Debug, Default)]
struct State {
    accounts: HashMap<String, String>,
    online: HashMap<Id, Online>,
    /// Address of each login, until the join takes it.
    addresses: HashMap<Id, String>,
    /// Account key -> (IP, expiry) of players who left logged in.
    sessions: HashMap<String, (String, Instant)>,
    task: Option<TaskId>,
}

#[derive(Debug)]
struct Shared {
    settings: Settings,
    file: PathBuf,
    state: Mutex<State>,
}

impl Shared {
    fn state(&self) -> MutexGuard<'_, State> {
        self.state.lock().unwrap_or_else(PoisonError::into_inner)
    }

    /// Whether the player is online and not logged in yet: everything it does is refused.
    fn locked(&self, uuid: Uuid) -> bool {
        self.state()
            .online
            .get(&id(uuid))
            .is_some_and(|p| !p.authed)
    }

    fn save(&self) {
        let text = store::format(&self.state().accounts);
        if let Err(e) = store::write(&self.file, &text) {
            soulshale_plugin::warn!("could not save {}: {e}", self.file.display());
        }
    }

    fn prompt(&self, player: &Player, registered: bool) {
        let m = self.settings.msg;
        let (title, line, sub) = if registered {
            (m.title_login, m.prompt_login, m.usage_login)
        } else {
            (m.title_register, m.prompt_register, m.usage_register)
        };
        let _ = player.send(Text::mini(line));
        let _ = player.title(&text!("<gold>{title}"), &Text::plain(sub), 0, 60, 10);
    }

    fn on_join(&self, uuid: Uuid, name: &str) {
        let key = name.to_lowercase();
        let player = Player::new(uuid);
        let mut state = self.state();
        let ip = state.addresses.remove(&id(uuid)).unwrap_or_default();
        let resumed = state
            .sessions
            .remove(&key)
            .is_some_and(|(at, until)| at == ip && !ip.is_empty() && Instant::now() < until);
        let registered = state.accounts.contains_key(&key);
        state.online.insert(
            id(uuid),
            Online {
                name: name.to_owned(),
                key,
                ip,
                authed: resumed && registered,
                deadline: Instant::now() + self.settings.login_timeout,
                attempts: 0,
                busy: false,
            },
        );
        drop(state);
        if resumed && registered {
            let _ = player.send(Text::mini(self.settings.msg.session_resumed));
        } else {
            self.prompt(&player, registered);
        }
    }

    fn on_leave(&self, uuid: Uuid) {
        let mut state = self.state();
        if let Some(p) = state.online.remove(&id(uuid))
            && p.authed
            && !self.settings.session.is_zero()
        {
            let until = Instant::now() + self.settings.session;
            state.sessions.insert(p.key, (p.ip, until));
        }
        let now = Instant::now();
        state.sessions.retain(|_, (_, until)| *until > now);
    }

    /// Once a second: kicks players whose time ran out and reminds the others.
    fn tick(&self) {
        let now = Instant::now();
        let mut late = Vec::new();
        let mut waiting = Vec::new();
        {
            let state = self.state();
            for (&(hi, lo), p) in state.online.iter().filter(|(_, p)| !p.authed) {
                let uuid = Uuid { hi, lo };
                if now >= p.deadline {
                    late.push(uuid);
                } else {
                    let left = p.deadline.saturating_duration_since(now).as_secs();
                    waiting.push((uuid, state.accounts.contains_key(&p.key), left));
                }
            }
        }
        let m = self.settings.msg;
        let limit = self.settings.login_timeout.as_secs();
        for uuid in late {
            let _ = Player::new(uuid).kick(Text::plain(fill(m.kick_timeout, &[("limit", &limit)])));
        }
        for (uuid, registered, left) in waiting {
            let cmd = if registered {
                m.usage_login
            } else {
                m.usage_register
            };
            let _ = Player::new(uuid).action_bar(Text::mini(&fill(
                m.reminder,
                &[("cmd", &cmd), ("left", &left)],
            )));
        }
    }
}

/// `/register a b`, `/login a`: the arguments split at spaces.
fn words(args: &str) -> Vec<String> {
    args.split_whitespace().map(str::to_owned).collect()
}

/// The player who runs the command, also through `/execute as <player>`.
fn caller(inv: &Invocation<'_>) -> Result<Player> {
    match inv.sender() {
        Sender::Entity(uuid) => Ok(Player::new(uuid)),
        _ => inv.player(),
    }
}

/// A password command: what it does with the player and the text after the command's name.
type PasswordCommand = fn(&Arc<Shared>, Player, &str) -> Result<()>;

/// The commands that take passwords. A player's line never reaches the server's command
/// handling, which would write it to the log: the `PlayerCommand` handler cancels it and runs
/// it here.
const PASSWORD_COMMANDS: [(&str, PasswordCommand); 5] = [
    ("register", register),
    ("reg", register),
    ("login", login),
    ("l", login),
    ("changepassword", change_password),
];

fn password_command(name: &str) -> Option<PasswordCommand> {
    PASSWORD_COMMANDS
        .iter()
        .find(|(n, _)| n.eq_ignore_ascii_case(name))
        .map(|&(_, run)| run)
}

/// The player, if it is online and not logged in.
fn pending(shared: &Shared, player: Player) -> Result<(Player, String, bool)> {
    let m = shared.settings.msg;
    let state = shared.state();
    let Some(p) = state.online.get(&id(player.uuid())) else {
        return Err(Error::msg(m.try_again));
    };
    if p.authed {
        return Err(Error::msg(m.already_logged_in));
    }
    if p.busy {
        return Err(Error::msg(m.checking));
    }
    Ok((player, p.key.clone(), state.accounts.contains_key(&p.key)))
}

fn check_length(shared: &Shared, password: &str) -> Result<()> {
    let min = shared.settings.min_len;
    if password.chars().count() < min {
        return Err(Error::msg(fill(
            shared.settings.msg.too_short,
            &[("min", &min)],
        )));
    }
    Ok(())
}

fn set_busy(shared: &Shared, player: Uuid, busy: bool) {
    if let Some(p) = shared.state().online.get_mut(&id(player)) {
        p.busy = busy;
    }
}

fn register(shared: &Arc<Shared>, player: Player, args: &str) -> Result<()> {
    let m = shared.settings.msg;
    let (player, key, registered) = pending(shared, player)?;
    if registered {
        return Err(Error::msg(m.name_taken));
    }
    let args = words(args);
    let [password, repeat] = args.as_slice() else {
        return Err(Error::msg(m.type_twice));
    };
    if password != repeat {
        return Err(Error::msg(m.mismatch));
    }
    check_length(shared, password)?;
    let shared = Arc::clone(shared);
    let password = password.clone();
    set_busy(&shared, player.uuid(), true);
    scheduler::run_async(move || {
        let hash = store::hash(&password);
        let mut guard = shared.state();
        let state = &mut *guard;
        let Some(p) = state.online.get_mut(&id(player.uuid())) else {
            return;
        };
        p.busy = false;
        let Ok(hash) = hash else {
            drop(guard);
            let _ = player.send(Text::mini(m.save_failed));
            return;
        };
        if state.accounts.contains_key(&key) {
            return;
        }
        p.authed = true;
        state.accounts.insert(key.clone(), hash);
        drop(guard);
        shared.save();
        soulshale_plugin::info!("{key} registered");
        let _ = player.send(Text::mini(m.registered));
    })?;
    Ok(())
}

fn login(shared: &Arc<Shared>, player: Player, args: &str) -> Result<()> {
    let m = shared.settings.msg;
    let (player, key, registered) = pending(shared, player)?;
    if !registered {
        return Err(Error::msg(m.not_registered));
    }
    let args = words(args);
    let [password] = args.as_slice() else {
        return Err(Error::msg(m.enter_password));
    };
    let hash = shared
        .state()
        .accounts
        .get(&key)
        .cloned()
        .unwrap_or_default();
    let shared = Arc::clone(shared);
    let password = password.clone();
    set_busy(&shared, player.uuid(), true);
    scheduler::run_async(move || {
        let ok = store::verify(&password, &hash);
        let mut state = shared.state();
        let Some(p) = state.online.get_mut(&id(player.uuid())) else {
            return;
        };
        p.busy = false;
        if ok {
            p.authed = true;
            drop(state);
            let _ = player.send(Text::mini(m.logged_in));
            return;
        }
        p.attempts += 1;
        let (attempts, name) = (p.attempts, p.name.clone());
        drop(state);
        let max = shared.settings.max_attempts;
        if attempts >= max {
            soulshale_plugin::warn!("{name}: wrong password {attempts} times, kicked");
            let _ = player.kick(Text::plain(m.kick_wrong_password));
        } else {
            let _ = player.send(Text::mini(&fill(
                m.wrong_password,
                &[("left", &(max - attempts))],
            )));
        }
    })?;
    Ok(())
}

fn change_password(shared: &Arc<Shared>, player: Player, args: &str) -> Result<()> {
    let m = shared.settings.msg;
    let key = {
        let state = shared.state();
        match state.online.get(&id(player.uuid())) {
            Some(p) if p.authed => p.key.clone(),
            _ => return Err(Error::msg(m.login_first)),
        }
    };
    let args = words(args);
    let [old, new] = args.as_slice() else {
        return Err(Error::msg(m.usage_change));
    };
    check_length(shared, new)?;
    let hash = shared
        .state()
        .accounts
        .get(&key)
        .cloned()
        .unwrap_or_default();
    let (shared, old, new) = (Arc::clone(shared), old.clone(), new.clone());
    scheduler::run_async(move || {
        if !store::verify(&old, &hash) {
            let _ = player.send(Text::mini(m.old_wrong));
            return;
        }
        let Ok(hash) = store::hash(&new) else {
            let _ = player.send(Text::mini(m.save_failed));
            return;
        };
        shared.state().accounts.insert(key, hash);
        shared.save();
        let _ = player.send(Text::mini(m.changed));
    })?;
    Ok(())
}

/// `/auth reset <name>`: forgets a player's password (it registers anew at its next join).
fn reset(shared: &Arc<Shared>, inv: &Invocation<'_>) -> Result<i32> {
    let m = shared.settings.msg;
    let key = inv.string("name").unwrap_or_default().to_lowercase();
    let (removed, online) = {
        let mut state = shared.state();
        state.sessions.remove(&key);
        let online: Vec<Uuid> = state
            .online
            .iter()
            .filter(|(_, p)| p.key == key)
            .map(|(&(hi, lo), _)| Uuid { hi, lo })
            .collect();
        (state.accounts.remove(&key).is_some(), online)
    };
    if !removed {
        return Err(Error::msg(fill(m.no_account, &[("name", &key)])));
    }
    shared.save();
    for uuid in online {
        let _ = Player::new(uuid).kick(Text::plain(m.kick_reset));
    }
    if !matches!(inv.sender(), Sender::Console) {
        soulshale_plugin::info!("password of {key} reset");
    }
    inv.reply(&Text::mini(&fill(m.reset_done, &[("name", &key)])))?;
    Ok(1)
}

type Cmd = Command<Auth, Concurrent>;

/// Registered for the client's command list and for `/execute as <player>`; a player's own
/// line is handled by the `PlayerCommand` handler before it gets here.
fn command(name: &str, run: PasswordCommand) -> Cmd {
    Cmd::literal(name).then(Cmd::argument("args", ArgType::GreedyString).executes(
        move |this, _ctx, inv| {
            run(
                &this.shared,
                caller(inv)?,
                inv.string("args").unwrap_or_default(),
            )?;
            Ok(1)
        },
    ))
}

#[derive(Debug)]
struct Auth {
    shared: Arc<Shared>,
}

/// Cancels every event of kind `E` whose player (`who`) is not logged in yet.
fn freeze<E: event::EventKind>(
    load: &mut Load<Auth, Concurrent>,
    who: fn(&E::Event<'_>) -> Uuid,
) -> Result<()> {
    load.on::<E>()
        .priority(Priority::LOWEST)
        .handle(move |this, _ctx, e| {
            if this.shared.locked(who(e)) {
                e.cancel();
            }
            Ok(())
        })?;
    Ok(())
}

impl ConcurrentPlugin for Auth {
    fn load(load: &mut Load<Self, Concurrent>) -> Result<Self> {
        let config = load.config(include_str!("../config.toml"))?;
        let file = soulshale_plugin::data_dir()?.join("accounts.txt");
        let accounts = match std::fs::read_to_string(&file) {
            Ok(text) => store::parse(&text),
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => HashMap::new(),
            // Starting without the accounts would let anyone register every name anew.
            Err(e) => return Err(Error::msg(format!("cannot read {}: {e}", file.display()))),
        };
        soulshale_plugin::info!("{} accounts", accounts.len());
        let shared = Arc::new(Shared {
            settings: Settings::read(&config),
            file,
            state: Mutex::new(State {
                accounts,
                ..State::default()
            }),
        });

        // Someone who logs in under the name of a logged-in player would kick it off.
        load.on::<event::PlayerLogin>().handle(|this, _ctx, e| {
            let key = e.name().to_lowercase();
            let mut state = this.shared.state();
            if state.online.values().any(|p| p.authed && p.key == key) {
                drop(state);
                e.cancel();
                e.set_message(&Text::plain(this.shared.settings.msg.name_online));
                return Ok(());
            }
            let ip = e
                .address()
                .rsplit_once(':')
                .map_or(e.address(), |(host, _)| host);
            state.addresses.insert(id(e.player()), ip.to_owned());
            Ok(())
        })?;
        load.on::<event::PlayerJoin>().handle(|this, _ctx, e| {
            this.shared.on_join(e.player(), e.name());
            Ok(())
        })?;
        load.on::<event::PlayerLeave>().handle(|this, _ctx, e| {
            this.shared.on_leave(e.player());
            Ok(())
        })?;

        load.on::<event::PlayerMove>()
            .priority(Priority::LOWEST)
            .handle(|this, _ctx, e| {
                // Turning the head and falling stay allowed (held in the air, Vanilla kicks for flying).
                let (from, to) = (e.from().pos, e.to().pos);
                let walks = from.x != to.x || from.z != to.z || to.y > from.y;
                if walks && this.shared.locked(e.player()) {
                    e.cancel();
                }
                Ok(())
            })?;
        load.on::<event::PlayerCommand>()
            .priority(Priority::LOWEST)
            .handle(|this, _ctx, e| {
                let text = e.text().trim_start();
                let (name, args) = text.split_once(' ').unwrap_or((text, ""));
                if let Some(run) = password_command(name) {
                    // Cancelled here, the line is neither logged nor run by the server.
                    e.cancel();
                    if let Err(err) = run(&this.shared, Player::new(e.player()), args) {
                        let message = err.message().unwrap_or(this.shared.settings.msg.try_again);
                        let _ = Player::new(e.player()).send(text!("<red>{message}"));
                    }
                } else if this.shared.locked(e.player()) {
                    e.cancel();
                    this.shared.prompt(&Player::new(e.player()), {
                        let state = this.shared.state();
                        state
                            .online
                            .get(&id(e.player()))
                            .is_some_and(|p| state.accounts.contains_key(&p.key))
                    });
                }
                Ok(())
            })?;
        freeze::<event::PlayerChat>(load, |e| e.player())?;
        freeze::<event::BlockBreak>(load, |e| e.player())?;
        freeze::<event::BlockPlace>(load, |e| e.player())?;
        freeze::<event::PlayerInteract>(load, |e| e.player())?;
        freeze::<event::PlayerInteractEntity>(load, |e| e.player())?;
        freeze::<event::PlayerAttackEntity>(load, |e| e.player())?;
        freeze::<event::PlayerDropItem>(load, |e| e.player())?;
        freeze::<event::PlayerSwapHands>(load, |e| e.player())?;
        freeze::<event::InventoryClick>(load, |e| e.player())?;
        freeze::<event::InventoryDrag>(load, |e| e.player())?;
        freeze::<event::EntityPickupItem>(load, |e| e.entity())?;
        // Nobody hurts a player who is logging in, and it hurts nobody.
        freeze::<event::EntityDamage>(load, |e| e.entity())?;
        freeze::<event::EntityDamage>(load, |e| e.attacker())?;

        for (name, run) in PASSWORD_COMMANDS {
            load.command(command(name, run))?;
        }
        load.command(
            Cmd::literal("auth").requires_level(3).then(
                Cmd::literal("reset").then(
                    Cmd::argument("name", ArgType::Word)
                        .executes(|this, _ctx, inv| reset(&this.shared, inv)),
                ),
            ),
        )?;
        Ok(Auth { shared })
    }

    fn enable(&self, _ctx: &Ctx<'_>) -> Result<()> {
        let shared = Arc::clone(&self.shared);
        let task = scheduler::every(Owner::Global, 20, 20, move |_ctx| {
            shared.tick();
            Ok(())
        })?;
        self.shared.state().task = Some(task);
        Ok(())
    }

    fn disable(&self, _ctx: &Ctx<'_>) -> Result<()> {
        if let Some(task) = self.shared.state().task.take() {
            let _ = task.cancel();
        }
        Ok(())
    }
}

soulshale_plugin::export_plugin!(concurrent Auth);
