# Authentication System

Players register with a username, email and password, then sign in with either
username or email. The server stores password hashes in SQLite, not plaintext
passwords.

Successful registration or sign-in redirects to `/dashboard` and sets an
HTTP-only session cookie. The server looks up the session in SQLite on
protected requests. Sessions expire after 24 hours; the server rejects expired
sessions on use. Signing out deletes the server-side session.

These are browser flows, not a programmatic authentication API. See the
[web interface](../technical/api.md) for routes and the
[development guide](../technical/development.md#local-server-and-player-smoke)
for how to exercise registration and joining a galaxy locally.
