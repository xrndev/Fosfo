# Community bot

Telegram bot for the Fosfo group. It creates the topics, answers commands, posts news and removes spam and messages with private keys. All its texts are in `src/texts.rs`.

1. Create the bot with [@BotFather](https://t.me/BotFather) and a group with Topics on.
2. Add the bot as an admin that can manage topics, pin and delete messages, and ban users.
3. Start it with `BOT_TOKEN` and send `/setup` in the group. It serves that group only.

`/setup` can be sent again: it only creates what is missing. `/admin` lists the commands for admins.

To try it without a real group: `cargo build -p fosfo-bot` and `node tools/test-telegram.mjs target/debug/fosfo-bot`.
