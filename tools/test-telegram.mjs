// Pretend Telegram to try the bot without a real group: node tools/test-telegram.mjs path/to/fosfo-bot
import http from 'node:http';
import fs from 'node:fs';
import os from 'node:os';
import path from 'node:path';
import { spawn } from 'node:child_process';

const G = -1001234567890, calls = [], queue = [], gone = new Set();
let topic = 10, message = 500, update = 1;
const admin = { id: 1, first_name: 'Owner' }, ana = { id: 2, first_name: 'Ana <b>' };
const answer = (method, b) => ({
  getMe: () => ({ id: 99, username: 'FosfoTvBot' }),
  getChatMember: () => b.user_id === 99 ? { status: 'administrator', can_manage_topics: true, can_pin_messages: true, can_delete_messages: true, can_restrict_members: true } : { status: b.user_id === 1 ? 'creator' : 'member' },
  getChat: () => ({ id: G, type: 'supergroup', is_forum: true }),
  getForumTopicIconStickers: () => [{ emoji: '❗️', custom_emoji_id: 'e1' }, { emoji: '📣', custom_emoji_id: 'e2' }],
  createForumTopic: () => ({ message_thread_id: ++topic }),
  sendMessage: () => ({ message_id: ++message }),
}[method] ?? (() => true))();
const server = http.createServer((q, r) => {
  let s = ''; q.on('data', d => s += d).on('end', () => {
    const method = q.url.split('/').pop(), b = JSON.parse(s || '{}');
    const reply = v => { r.setHeader('content-type', 'application/json'); r.end(JSON.stringify({ ok: true, result: v })) };
    if (method !== 'getUpdates') { calls.push([method, b]); 
      if (method === 'editMessageText' && gone.has(b.message_id)) return r.end(JSON.stringify({ ok: false, description: 'Bad Request: message to edit not found' }));
      return reply(answer(method, b)) }
    setTimeout(() => reply(queue.splice(0)), 50);
  });
});
await new Promise(r => server.listen(0, '127.0.0.1', r));
const file = path.join(fs.mkdtempSync(path.join(os.tmpdir(), 'fosfo-bot-')), 'bot.json');
const start = () => spawn(process.argv[2], { env: { ...process.env, BOT_TOKEN: '1:test', BOT_API: `http://127.0.0.1:${server.address().port}`, BOT_DATA: file }, stdio: 'inherit' });
let bot = start();
const send = async (from, text, more = {}, wait = 400) => {
  calls.length = 0;
  queue.push({ update_id: update++, message: { message_id: ++message, from, chat: { id: G, type: 'supergroup', is_forum: true }, text, ...more } });
  await new Promise(r => setTimeout(r, wait));
  return calls.map(c => [...c]);
};
let failed = 0;
const check = (name, ok, got) => { console.log(ok ? 'ok  ' : 'FAIL', name, ok ? '' : JSON.stringify(got)); if (!ok) failed++ };
const said = c => c.filter(x => x[0] === 'sendMessage').map(x => x[1].text).join('\n'), did = (c, m) => c.filter(x => x[0] === m);
let c;
c = await send(ana, '/setup', {}, 1200); check('only admins set up', /only for admins/.test(said(c)) && !did(c, 'createForumTopic').length, c);
c = await send(admin, '/setup', {}, 2500); check('creates 7 topics, closes 2, pins 9', did(c, 'createForumTopic').length === 7 && did(c, 'closeForumTopic').length === 2 && did(c, 'pinChatMessage').length === 9 && did(c, 'createForumTopic')[3][1].icon_custom_emoji_id === 'e1' && /Ready. 7 new/.test(said(c)), c);
bot.kill(); await new Promise(r => setTimeout(r, 300)); bot = start();
c = await send(admin, '/setup', {}, 1500); check('after a restart it creates none again', !did(c, 'createForumTopic').length && !did(c, 'pinChatMessage').length && /Ready. 0 new/.test(said(c)), c);
gone.add(did(c, 'editMessageText')[3][1].message_id);
c = await send(admin, '/setup', {}, 1500); check('replaces only the pinned message that was deleted', did(c, 'pinChatMessage').length === 1 && did(c, 'sendMessage').length === 2, c);
c = await send(ana, '/topics', { message_thread_id: 13, is_topic_message: true }); check('links topics, in the same topic', /t\.me\/c\/1234567890\/11/.test(said(c)) && c[0][1].message_thread_id === 13, c);
c = await send(ana, '/topics', { message_thread_id: 13, is_topic_message: true }); check('does not repeat itself', !c.length, c);
c = await send(ana, '/bug@FosfoTvBot'); check('bug form with button', /Fosfo version/.test(said(c)) && c[0][1].reply_markup, c);
c = await send(ana, 'use https://x.y/KEY/manifest.json'); check('deletes keys', did(c, 'deleteMessage').length === 1 && /private key/.test(said(c)) && !/<b>,/.test(said(c)), c);
c = await send(admin, 'https://x.y/manifest.json'); check('but not from admins', !did(c, 'deleteMessage').length, c);
c = await send(ana, 'see https://a.b', { entities: [{ type: 'url' }] }); check('old members may link', !c.length, c);
c = await send(ana, undefined, { new_chat_members: [ana] }); check('welcomes, with the website and GitHub', /Welcome, Ana &lt;b&gt;!/.test(said(c)) && /fosfo\.tv/.test(JSON.stringify(c)) && /github\.com/.test(JSON.stringify(c)), c);
c = await send(ana, 'see https://a.b', { entities: [{ type: 'url' }] }); check('new members may not link', did(c, 'deleteMessage').length === 1, c);
c = await send(ana, '/ban', { reply_to_message: { message_id: 3, from: admin } }); check('members cannot ban', !did(c, 'banChatMember').length, c);
c = await send(admin, '/ban', { reply_to_message: { message_id: 3, from: admin } }); check('admins cannot be banned', !did(c, 'banChatMember').length, c);
for (let i = 0; i < 3; i++) c = await send(admin, '/warn spam', { reply_to_message: { message_id: 3, from: ana } });
check('third warning mutes', did(c, 'restrictChatMember').length === 1, c);
c = await send(admin, '/mute 2h', { reply_to_message: { message_id: 3, from: ana } }); check('mutes for two hours', Math.abs(did(c, 'restrictChatMember')[0]?.[1].until_date - Date.now() / 1000 - 7200) < 5, c);
c = await send(admin, '/news Out <now>'); check('posts news', did(c, 'sendMessage').some(x => x[1].message_thread_id === 11 && x[1].text === 'Out &lt;now&gt;') && did(c, 'pinChatMessage').length === 1, c);
c = await send(admin, '/setup', { chat: { id: -100777, type: 'supergroup', is_forum: true } }); check('ignores other groups', !c.length, c);
c = await send(ana, '/status', { chat: { id: 2, type: 'private' } }, 6000); check('answers in private', /Website/.test(said(c)), c);
bot.kill(); server.close(); fs.rmSync(path.dirname(file), { recursive: true });
console.log(failed ? `${failed} failed` : 'all good'); process.exit(failed ? 1 : 0);
