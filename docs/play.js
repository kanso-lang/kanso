/* kanso playground: the editor, the examples, and the repl strip. The engine
   and the tokenizer live in kanso-engine.js, shared with the landing page. */
'use strict';

const { ready, playSource, highlight, callKanso, lsp } = window.KansoEngine;
/* ---------- editor: transparent textarea over a highlighted mirror ---------- */

const editor = document.getElementById('editor');
const mirror = document.getElementById('mirror');
/* the <pre> is the scroll container (overflow:auto); the <code> mirror
   inside it is inline and can't scroll, so the highlight layer must be
   scrolled via its parent to track the textarea */
const mirrorScroll = mirror.parentElement;
const output = document.getElementById('output');
const runButton = document.getElementById('run');
const examples = document.getElementById('examples');
const replForm = document.getElementById('repl-form');
const replInput = document.getElementById('repl-input');
const replLog = document.getElementById('repl-log');

function syncMirror() {
  mirror.innerHTML = highlight(editor.value) + '\n';
  mirrorScroll.scrollTop = editor.scrollTop;
  mirrorScroll.scrollLeft = editor.scrollLeft;
}

async function run() {
  const result = await playSource(editor.value);
  const badge = { native: '⚡ compiled to wasm in your tab', interp: 'interpreted', error: '' }[result.engine];
  output.textContent = (result.text || '(no output)') + (badge ? `\n\n— ${badge}` : '');
  output.classList.toggle('play-error', result.code !== 0);
}

editor.addEventListener('input', syncMirror);
editor.addEventListener('scroll', () => {
  mirrorScroll.scrollTop = editor.scrollTop;
  mirrorScroll.scrollLeft = editor.scrollLeft;
});
editor.addEventListener('keydown', (event) => {
  if ((event.metaKey || event.ctrlKey) && event.key === 'Enter') {
    event.preventDefault();
    run();
  }
  if (event.key === 'Tab') {
    event.preventDefault();
    const at = editor.selectionStart;
    editor.setRangeText('  ', at, editor.selectionEnd, 'end');
    syncMirror();
  }
});
runButton.addEventListener('click', run);

/* ---------- repl strip ---------- */

function replEcho(cls, text) {
  const line = document.createElement('div');
  line.className = cls;
  line.textContent = text;
  replLog.appendChild(line);
  replLog.scrollTop = replLog.scrollHeight;
}

replForm.addEventListener('submit', async (event) => {
  event.preventDefault();
  const input = replInput.value;
  if (!input.trim()) return;
  replInput.value = '';
  replEcho('repl-in', '» ' + input);
  /* callKanso reaches into the module directly, so unlike playSource it has
     no load of its own to wait on */
  await ready();
  const { code, text } = callKanso('kanso_repl_eval', input);
  if (text) replEcho(code === 0 ? 'repl-out' : 'repl-out play-error', text.trimEnd());
});

/* ---------- the language server: diagnostics and hover ----------

   The buffer is a document the tab's language server holds, the same server
   `kanso lsp` gives an editor. Each edit sends the whole text after a pause;
   the server answers with the diagnostics `kanso check` would print, and a
   hover asks it what the compiler inferred for the name under the pointer.
   It sits above the examples because the browser differential reads every
   backtick after `const EXAMPLES` as the edge of a sample. */

const URI = 'playground.kso';
const problems = document.getElementById('problems');
const tip = document.getElementById('hover');
let serving = false;
let version = 0;
let typing = null;
let pointing = null;
let diagnostics = [];

function publish(messages) {
  for (const m of messages) {
    if (m.method === 'textDocument/publishDiagnostics') {
      diagnostics = m.params.diagnostics;
      problems.textContent = diagnostics
        .map((d) => `line ${d.range.start.line + 1}: ${d.message}`)
        .join('\n');
      problems.hidden = diagnostics.length === 0;
    }
  }
  return messages.find((m) => m.id !== undefined);
}

function serve() {
  lsp({ jsonrpc: '2.0', id: 0, method: 'initialize', params: { capabilities: {} } });
  publish(lsp({ jsonrpc: '2.0', method: 'textDocument/didOpen', params: {
    textDocument: { uri: URI, languageId: 'kanso', version, text: editor.value },
  } }));
  serving = true;
}

function changed() {
  hideTip();
  if (!serving) return;
  clearTimeout(typing);
  typing = setTimeout(() => {
    version += 1;
    publish(lsp({ jsonrpc: '2.0', method: 'textDocument/didChange', params: {
      textDocument: { uri: URI, version },
      contentChanges: [{ text: editor.value }],
    } }));
  }, 300);
}

/* The line and column under the pointer. The textarea is monospace, so a
   column is a fixed width, measured once from the font it renders in. */
let cell = null;
function measure() {
  const style = getComputedStyle(editor);
  const probe = document.createElement('canvas').getContext('2d');
  probe.font = `${style.fontSize} ${style.fontFamily}`;
  cell = {
    width: probe.measureText('m'.repeat(64)).width / 64,
    height: parseFloat(style.lineHeight),
    left: parseFloat(style.paddingLeft),
    top: parseFloat(style.paddingTop),
  };
}

function pointAt(event) {
  if (!cell) measure();
  const box = editor.getBoundingClientRect();
  const x = event.clientX - box.left - cell.left + editor.scrollLeft;
  const y = event.clientY - box.top - cell.top + editor.scrollTop;
  if (x < 0 || y < 0) return null;
  return { line: Math.floor(y / cell.height), character: Math.floor(x / cell.width) };
}

function hideTip() {
  clearTimeout(pointing);
  tip.hidden = true;
}

function within(range, at) {
  return range.start.line === at.line && range.start.character <= at.character
    && at.character < Math.max(range.end.character, range.start.character + 1);
}

function showTip(at) {
  const reply = publish(lsp({ jsonrpc: '2.0', id: 1, method: 'textDocument/hover', params: {
    textDocument: { uri: URI }, position: at,
  } }));
  const lines = [];
  for (const d of diagnostics) if (within(d.range, at)) lines.push(`<span class="play-error">${d.message.replace(/&/g, '&amp;').replace(/</g, '&lt;')}</span>`);
  if (reply && reply.result) {
    const body = reply.result.contents.value.replace(/^```kanso\n/, '').replace(/\n```$/, '');
    lines.push(highlight(body));
  }
  if (lines.length === 0) return;
  tip.innerHTML = lines.join('\n');
  tip.style.left = `${cell.left + at.character * cell.width - editor.scrollLeft}px`;
  tip.style.top = `${cell.top + (at.line + 1) * cell.height - editor.scrollTop + 4}px`;
  tip.hidden = false;
}

editor.addEventListener('input', changed);
editor.addEventListener('scroll', hideTip);
editor.addEventListener('mouseleave', hideTip);
editor.addEventListener('mousemove', (event) => {
  if (!serving) return;
  const at = pointAt(event);
  hideTip();
  if (at) pointing = setTimeout(() => showTip(at), 350);
});

/* ---------- examples ---------- */

const EXAMPLES = {
  hello: `print "hello, kanso"
`,
  dispatch: `fn fact 0
  1

fn fact n
  n * fact (n - 1)

print "20! = {fact 20}"
`,
  json: `import "std/json"

fn report f:json/parse_failure
  "did not parse: {f.reason} at byte {f.position}"

fn report doc
  "title {doc["title"]}, {length doc} fields in all"

good = "\\{\\"title\\": \\"kanso\\", \\"stars\\": 3}"

torn = "\\{\\"title\\": \\"kanso\\", \\"stars\\": }"
print (report (json/decode good))
print (report (json/decode torn))
`,
  failure: `type odd
  n

fn half n
  halved n (n % 2)

fn halved n 0
  n / 2

fn halved n _
  odd n

# take this arm away and the program does not compile
fn describe (odd n)
  "{n} has no whole half"

fn describe n
  "half is {n}"

print (describe (half 42)) .> (_ -> print (describe (half 7)))
`,
  pipes: `import "std/list"

total = [9 1 8 2 7] . sort . map (n -> n * n) . sum
print "sum of squares: {total}"
`,
  ordering: `import "std/list"

fn cheapest all
  first (sort all)

prices = [520 380 450 610 290]
# these two share nothing: the compiler is free to run them in parallel

low = cheapest prices

total = sum prices
# report consumes both, so it waits for both -- the barrier is the data
report low total

fn report none _
  print "nothing to sell"

fn report best whole
  print "cheapest: {best} yen / total: {whole} yen"
`,
  fanout: `# in go this is four goroutines, a channel, a WaitGroup, and a select.
# in kanso the channel is the data flow itself: fan-out is a map whose
# calls share nothing (the compiler is free to run them in parallel),
# and fan-in is whatever consumes the results -- the join is the data.
# go's select-over-message-types is kanso's dispatch-over-message-types:
# one arm per message, no select statement -- the redux example's update
# and notify arms are exactly that receive loop.
import "std/list"

fn fetch_quote city
  length city * 130

cities = ["tokyo" "kyoto" "osaka" "sapporo"]

quotes = map cities (c -> fetch_quote c)

cheapest = first (sort quotes)
print "four lookups fanned out, one answer fanned in: {cheapest} yen"
`,
  tie: `# two people who point at each other. in most languages this needs a
# nullable field you check forever after, or a second pass that patches the
# link once both halves exist. list/tie calls the maker once for each name
# and hands it a ref that reaches any of the others by name, so every record
# is built whole and the cycle is ordinary immutable data.
import "std/list"

type person
  name
  partner

fn other "ada"
  "bob"

fn other _
  "ada"

people = list/tie ["ada" "bob"] (name ref -> person name (ref (other name)))

fn ring none
  "nobody by that name"

fn ring p
  "{p.name} <-> {p.partner.name} <-> {p.partner.partner.name}"

print (ring people["ada"])
`,
  contained: `# the same knot, but crossing call boundaries and then thrown away in
# bulk. ping_pong hands the cycle out as an ordinary return value,
# round_trip walks two hops of it as an ordinary argument, and the loop
# builds two thousand of them and keeps none. each call's nodes are born
# and die inside one iteration, so the arena rewinds them whole -- no
# counting, no collector, and peak memory does not move with the count.
import "std/list"

type node
  name
  peer

fn ping_pong label
  linked = (id ref -> node id (ref (if (id == label) "pong" label)))
  home (list/tie [label "pong"] linked) label

fn home b:list/broken_link _
  b

fn home nodes label
  nodes[label]

fn round_trip none
  "nobody"

fn round_trip n
  n.peer.peer.name

fn hop none
  "nobody"

fn hop n
  n.peer.name

fn spin 0 acc
  acc

fn spin n acc
  spin (n - 1) (acc + length (round_trip (ping_pong "ping")))

knot = ping_pong "ping"
print "one hop: {hop knot}"
  .> (_ -> print "back home: {round_trip knot}")
  .> (_ -> print "two thousand more, all discarded: {spin 2000 0}")
`,
  currying: `# & holds a function's first arguments and waits for the rest.
# tax is a two-argument function; &tax 8 fixes the rate and hands back
# something that still wants a price. that is an ordinary value -- bind it,
# name it, pass it to another function -- with no lambda and no wrapper.
fn tax rate price
  price + price * rate / 100

fn quote pricer amount
  "{amount} becomes {pricer amount}"

local = &tax 8

luxury = &tax 20
print "one rate:  {quote local 250}"
  .> (_ -> print "the other: {quote luxury 250}")
  .> (_ -> print "and the same partial again: {local 100}")
`,
  running: `# & supplies arguments; it never runs anything. supply every argument an
# arm takes and you still have a value -- one that is waiting to be called.
# () is what calls it, and the two are complements: & gives without running,
# () runs without giving.
fn tax rate price
  price + price * rate / 100

local = &tax 8

on_250 = &tax 8 250
print "still waiting: {on_250}"
  .> (_ -> print "supplied one, called with the other: {local 250}")
  .> (_ -> print "supplied both, then called: {on_250()}")
`,
  join: `# two effects with no order between them -- parallel is the default, so
# plain lines say it. prepare is the group, and the .> after it serves
# only once both have settled.
fn prepare tea
  print "steeping the {tea}"
  print "warming the cups"

prepare "sencha" .> (_ -> print "serving")
`,
  concurrency: `# in go, two things at once + waiting for both is a goroutine, a
# channel or WaitGroup, and a select. in kanso bare lines already run as
# cooperative green threads: the scheduler overlaps them, and .> chains
# steps within a thread. brew blocks on a slow steep while rolls chains
# the dice beside it, so every roll lands during the steep. (in the browser
# sleep is instant, but the interleaved ORDER matches a live run.)
import "std/math"
import "std/time"

fn roll i
  math/random 6 .> (n -> print "roll {i}: a {n + 1}")

brew = print "brew: steeping"
  .> (_ -> time/sleep 60)
  .> (_ -> print "brew: poured")
rolls = roll 1
  .> (_ -> roll 2)
  .> (_ -> roll 3)
  .> (_ -> roll 4)
  .> (_ -> roll 5)
brew
rolls
`,
  redux: `import "std/time"

type deposit
  amount

type logger

type refusal
  reason

type withdraw
  amount

fn drive store actions i sub out
  step store actions i sub out actions[i]

fn notify logger (deposit n) balance
  print "[logger] +{n} yen in -> the till holds {balance}"

fn notify logger (withdraw n) balance
  print "[logger] -{n} yen out -> the till holds {balance}"

moves = [(deposit 100) (withdraw 30) (withdraw 60) (deposit 5)]
drive 0 moves 1 logger (print "the till opens at 0 yen")

fn step _ _ _ _ out none
  out .> (_ -> print "the till closes")

fn step store actions i sub out action
  advance (update store action) actions i sub out action

fn advance (refusal reason) _ _ _ out _
  out .> (_ -> print "the till refuses: {reason}")

fn advance next actions i sub out action
  told = out .> (_ -> notify sub action next) .> (_ -> time/sleep 350)
  drive next actions (i + 1) sub told

fn update balance (deposit n)
  balance + n

fn update balance (withdraw n)
  if (balance < n) (refusal "overdrawn: {n} against {balance}") (balance - n)
`,
};

examples.addEventListener('change', () => {
  editor.value = EXAMPLES[examples.value];
  syncMirror();
  changed();
  run();
});

// a reload restores the browser's remembered dropdown choice while the
// editor resets to the first example — pin the two together at startup
examples.value = 'hello';

ready().then(() => {
  output.textContent = 'ready — ⌘⏎ runs';
  serve();
  run();
});
syncMirror();
