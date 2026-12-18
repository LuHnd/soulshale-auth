//! What players read, per `language` of `config.toml`. Chat lines take markup (`<green>`);
//! errors and kick reasons are plain text. `{name}` placeholders are filled by `fill`.

#[derive(Debug)]
pub struct Messages {
    pub title_login: &'static str,
    pub title_register: &'static str,
    pub prompt_login: &'static str,
    pub prompt_register: &'static str,
    pub usage_login: &'static str,
    pub usage_register: &'static str,
    /// `{cmd}`, `{left}` seconds.
    pub reminder: &'static str,
    pub session_resumed: &'static str,
    /// `{limit}` seconds.
    pub kick_timeout: &'static str,
    pub kick_wrong_password: &'static str,
    pub kick_reset: &'static str,
    pub name_online: &'static str,
    pub try_again: &'static str,
    pub already_logged_in: &'static str,
    pub checking: &'static str,
    /// `{min}` characters.
    pub too_short: &'static str,
    pub name_taken: &'static str,
    pub type_twice: &'static str,
    pub mismatch: &'static str,
    pub save_failed: &'static str,
    pub registered: &'static str,
    pub not_registered: &'static str,
    pub enter_password: &'static str,
    pub logged_in: &'static str,
    /// `{left}` attempts.
    pub wrong_password: &'static str,
    pub login_first: &'static str,
    pub usage_change: &'static str,
    pub old_wrong: &'static str,
    pub changed: &'static str,
    /// `{name}`.
    pub no_account: &'static str,
    /// `{name}`.
    pub reset_done: &'static str,
}

pub const EN: Messages = Messages {
    title_login: "Log in",
    title_register: "Register",
    prompt_login: "<yellow>Enter your password: <white>/login password",
    prompt_register: "<yellow>Choose a password and type it twice: <white>/register password password",
    usage_login: "/login password",
    usage_register: "/register password password",
    reminder: "<yellow>{cmd} <gray>· {left} s",
    session_resumed: "<green>Logged in automatically (same IP as last time).",
    kick_timeout: "You didn't log in within {limit} seconds.",
    kick_wrong_password: "Wrong password.",
    kick_reset: "An admin reset your password. Join and register again.",
    name_online: "A player with this name is already online.",
    try_again: "Wait a second and try again.",
    already_logged_in: "You are already logged in.",
    checking: "Checking your password, wait a moment.",
    too_short: "The password must be at least {min} characters long.",
    name_taken: "This name is already registered. If it is yours: /login password",
    type_twice: "Type the password twice: /register password password",
    mismatch: "The passwords don't match.",
    save_failed: "<red>Could not save the password. Try again.",
    registered: "<green>You are registered. Next time log in with <white>/login password",
    not_registered: "This name is not registered yet: /register password password",
    enter_password: "Enter your password: /login password",
    logged_in: "<green>You are logged in.",
    wrong_password: "<red>Wrong password. Attempts left: {left}.",
    login_first: "Log in first: /login password",
    usage_change: "Enter the old and the new password: /changepassword old new",
    old_wrong: "<red>The old password is wrong.",
    changed: "<green>Password changed.",
    no_account: "{name} is not registered.",
    reset_done: "<green>Reset the password of {name}.",
};

pub const RU: Messages = Messages {
    title_login: "Вход",
    title_register: "Регистрация",
    prompt_login: "<yellow>Введи пароль: <white>/login пароль",
    prompt_register: "<yellow>Придумай пароль и введи его два раза: <white>/register пароль пароль",
    usage_login: "/login пароль",
    usage_register: "/register пароль пароль",
    reminder: "<yellow>{cmd} <gray>· {left} с",
    session_resumed: "<green>Ты недавно заходил с этого IP, пароль не нужен.",
    kick_timeout: "Не успел войти за {limit} с. Зайди снова.",
    kick_wrong_password: "Неверный пароль.",
    kick_reset: "Админ сбросил твой пароль. Зайди и зарегистрируйся заново.",
    name_online: "Игрок с этим ником уже на сервере.",
    try_again: "Подожди секунду и попробуй ещё раз.",
    already_logged_in: "Ты уже вошёл.",
    checking: "Пароль проверяется, подожди.",
    too_short: "Пароль должен быть не короче {min} символов.",
    name_taken: "Этот ник уже зарегистрирован. Если он твой: /login пароль",
    type_twice: "Введи пароль два раза: /register пароль пароль",
    mismatch: "Пароли не совпадают.",
    save_failed: "<red>Не удалось сохранить пароль. Попробуй ещё раз.",
    registered: "<green>Ты зарегистрирован. В следующий раз входи через <white>/login пароль",
    not_registered: "Этот ник ещё не зарегистрирован: /register пароль пароль",
    enter_password: "Введи пароль: /login пароль",
    logged_in: "<green>Ты вошёл.",
    wrong_password: "<red>Неверный пароль. Осталось попыток: {left}.",
    login_first: "Сначала войди: /login пароль",
    usage_change: "Введи старый и новый пароль: /changepassword старый новый",
    old_wrong: "<red>Старый пароль не подходит.",
    changed: "<green>Пароль изменён.",
    no_account: "Игрок {name} не зарегистрирован.",
    reset_done: "<green>Пароль {name} сброшен.",
};

pub fn by_language(language: &str) -> Option<&'static Messages> {
    match language {
        "en" => Some(&EN),
        "ru" => Some(&RU),
        _ => None,
    }
}

/// `fill("{a} and {b}", &[("a", "1"), ("b", "2")])` is `"1 and 2"`.
pub fn fill(template: &str, values: &[(&str, &dyn std::fmt::Display)]) -> String {
    values
        .iter()
        .fold(template.to_owned(), |text, (key, value)| {
            text.replace(&format!("{{{key}}}"), &value.to_string())
        })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn fills_placeholders() {
        assert_eq!(
            fill(EN.reminder, &[("cmd", &"/login x"), ("left", &42)]),
            "<yellow>/login x <gray>· 42 s"
        );
        assert_eq!(
            fill(RU.too_short, &[("min", &6)]),
            "Пароль должен быть не короче 6 символов."
        );
    }

    #[test]
    fn languages() {
        assert_eq!(by_language("ru").map(|m| m.logged_in), Some(RU.logged_in));
        assert!(by_language("de").is_none());
    }
}
