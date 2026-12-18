# soulshale-auth

Password login for offline-mode [Soulshale](https://github.com/hthoene/soulshale) servers. No client mod needed.

Download `soulshale-auth-<version>.soul` from [Releases](https://github.com/LuHnd/soulshale-auth/releases), put it in `plugins/` and restart the server. Requires Soulshale 0.1.0-beta.33 or newer.

## Commands

| Command | Who |
|---|---|
| `/register <password> <password>`, `/reg` | New players |
| `/login <password>`, `/l` | Registered players |
| `/changepassword <old> <new>` | Logged-in players |
| `/auth reset <name>` | Operators (level 3) and the console |

Until a player logs in, they can't move, chat, use other commands or interact with the world, and they can't take or deal damage. They are kicked if they don't log in in time or enter a wrong password too many times.

A player who rejoins from the same IP shortly after leaving is logged in automatically. A second player can't join under the name of someone who is already logged in.

Passwords are stored as Argon2id hashes in `plugins/soulshale-auth/accounts.txt` and never appear in the server log. Names are case-insensitive.

## Configuration

`plugins/soulshale-auth/config.toml`, applied on restart:

| Key | Default | |
|---|---|---|
| `login-timeout` | `60` | Seconds to log in |
| `max-attempts` | `3` | Wrong passwords before a kick |
| `session-minutes` | `10` | How long a rejoin from the same IP skips the password; `0` turns it off |
| `min-password-length` | `4` | |
| `language` | `en` | `en` or `ru` |

## Building

```sh
docker run --rm -v "$PWD:/src" -w /src rust:1.99 sh build.sh
```

Writes `dist/soulshale-auth-<version>.soul` for Linux x86_64 (glibc 2.28+). A pushed `v*` tag builds a GitHub release.

## License

Apache-2.0
