# Web Interface

Galactic War serves browser pages and handles form submissions. It does not
currently expose a supported JSON or WebSocket API. For local startup see the
[development guide](development.md#local-server-and-player-smoke).

The router in `crates/bin/src/main.rs` is the source of truth. Entry points
include:

| Route                           | Browser behavior                             |
| ------------------------------- | -------------------------------------------- |
| `GET /`                         | Browse or create a galaxy                    |
| `GET /:galaxy/stats`            | View galaxy statistics and system activity   |
| `GET`, `POST /register`         | Show and submit the registration form        |
| `GET`, `POST /login`            | Show and submit the login form               |
| `GET /dashboard`                | View or join galaxies while signed in        |
| `POST /join-galaxy`             | Join a galaxy from the dashboard             |
| `GET /galaxy/:galaxy/dashboard` | View your account and systems in that galaxy |

See [Authentication](../user-accounts/authentication.md) for how browser
sessions work.
