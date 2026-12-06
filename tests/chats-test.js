import {chatTitle, countPairs, normalizeIndex, turnsFrom, upsertChat, zipMessages} from '../src/chats.js';

function assert(cond, message) {
    if (!cond)
        throw new Error(message);
}

assert(chatTitle('  hello\nmore') === 'hello', chatTitle('  hello\nmore'));
assert(chatTitle('x'.repeat(90)).length === 80, 'title length');

const index = upsertChat({openId: '', chats: []}, {
    id: 'conv_1',
    title: 'hello',
    createdAt: 10,
    turns: [{sentAt: 5, elapsedMs: 1200}],
});
assert(index.openId === 'conv_1' && index.chats.length === 1, 'insert chat');
const again = upsertChat(index, {
    id: 'conv_1',
    title: 'hello',
    createdAt: 10,
    turns: [{sentAt: 5, elapsedMs: 2200}],
});
assert(again.chats.length === 1 && again.chats[0].turns[0].elapsedMs === 2200, 'update chat');

const messages = zipMessages([
    {role: 'user', text: 'Hi'},
    {role: 'assistant', text: 'Hello'},
], [{sentAt: 50, elapsedMs: 1500}]);
assert(messages[0].sentAt === 50 && messages[1].elapsedMs === 1500, JSON.stringify(messages));
assert(countPairs(messages) === 1, 'pairs');
assert(turnsFrom(messages)[0].elapsedMs === 1500, 'turns');
const counted = zipMessages([
    {role: 'user', text: 'Hi'},
    {role: 'assistant', text: 'Hello'},
], [{sentAt: 50, elapsedMs: 1500, inputTokens: 1200, outputTokens: 40}]);
assert(counted[0].inputTokens === 1200 && counted[1].outputTokens === 40, JSON.stringify(counted));
assert(turnsFrom(counted)[0].inputTokens === 1200 && turnsFrom(counted)[0].outputTokens === 40, 'usage turns');
assert(normalizeIndex({chats: [{id: 4, turns: [{inputTokens: 3.2, outputTokens: -1}]}]}).chats[0].turns[0].inputTokens === 3, 'usage normalize');
assert(normalizeIndex({chats: [{id: 4}]}).chats[0].id === '4', 'id string');
const guided = zipMessages([
    {role: 'user', text: '# Check\nexit 0 · 6s'},
    {role: 'assistant', text: 'The check passed.'},
], [{sentAt: 9, elapsedMs: 400, kind: 'results', summary: 'Results · Exit 0 · 6s'}]);
assert(guided[0].kind === 'results' && guided[0].summary === 'Results · Exit 0 · 6s', JSON.stringify(guided[0]));
assert(turnsFrom(guided)[0].kind === 'results' && turnsFrom(guided)[0].summary === 'Results · Exit 0 · 6s', 'kind turn');

print('chat tests passed');
