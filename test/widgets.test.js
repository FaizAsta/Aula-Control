'use strict';

/*
 * Edit layout (the pencil in the header, js/widgets.js, css/widgets.css): the page has what the script needs, and the
 * Russian and Arabic dictionaries translate every new piece of text.
 */

const test = require('node:test');
const assert = require('node:assert/strict');
const fs = require('node:fs');
const path = require('node:path');

const src = (...p) => fs.readFileSync(path.join(__dirname, '..', 'src', ...p), 'utf8');
const html = src('index.html');

test('the header has the pencil, Reset layout and Done, and the page loads the script and the stylesheet', () => {
  for (const id of ['wgEdit', 'wgBar', 'wgReset', 'wgDone']) assert.match(html, new RegExp(`id="${id}"`), id);
  assert.match(html, /<link rel="stylesheet" href="css\/widgets\.css">/);
  assert.match(html, /<script src="js\/widgets\.js"><\/script>/);
  assert.ok(html.indexOf('<script src="js/widgets.js">') > html.indexOf('<script src="js/app.js">'), 'widgets.js runs after app.js');
});

test('the Lighting page is a grid of cards, each with a name, a starting width and a narrowest width', () => {
  const grid = html.match(/<div class="split wgrid" data-wgrid="lighting">/);
  assert.ok(grid, 'the lighting grid');
  const cards = [...html.matchAll(/class="(?:block|group) wg" data-wid="(\w+)" data-wc="(\d+)" data-wmin="(\d+)"/g)];
  assert.deepEqual(cards.map((m) => m[1]), ['effhead', 'effect', 'bright', 'speed', 'color', 'sleep']);
  for (const [, id, wc, wmin] of cards) {
    assert.ok(+wc >= 1 && +wc <= 12, `${id} starting width`);
    assert.ok(+wmin >= 1 && +wmin <= +wc, `${id} narrowest width`);
  }
});

test('every control the app code looks up by id is still on the page, inside its own card', () => {
  for (const id of ['cardBright', 'cardSpeed', 'cardColor', 'sleepSel', 'effects', 'effNote']) assert.match(html, new RegExp(`id="${id}"`), id);
  // the music, screen and GIF panels are put into the group of #cardBright: it must still be a .group
  assert.match(html, /<div class="group wg" data-wid="bright"[^>]*>\s*<div class="field" id="cardBright">/);
});

test('the script saves under aula.widgets and never moves a card in the DOM (that would restart the glass layers)', () => {
  const js = src('js', 'widgets.js');
  assert.match(js, /'aula\.widgets'/);
  assert.doesNotMatch(js, /\.(appendChild|insertBefore|insertAdjacentElement)\(\s*(it|x|item)\.el/);
  assert.match(js, /\.style\.order\s*=/);
});

test('the new text is translated into Russian and Arabic', () => {
  const strings = [
    'Edit layout', 'Reset layout', 'Put the cards back where they started', 'Done', 'Change size',
    'Drag a card to move it, pull its corner to resize it, or press − to remove it.', 'Removed cards', 'Effect description',
    'Remove the {name} card', 'Add back the {name} card', // patterns: the code builds them as `Remove the ${label} card`
  ];
  for (const f of ['i18n-ru.js', 'i18n-ar.js']) {
    const dict = src('js', f);
    for (const s of strings) assert.ok(dict.includes(JSON.stringify(s) + ':'), `${f}: ${s}`);
    assert.ok(!dict.includes('"Drag a card to move it. Pull an edge to resize.":'), `${f}: the old hint is gone`);
  }
  const skip = ['Done', 'Change size', 'Remove the {name} card', 'Add back the {name} card'];
  for (const s of strings.filter((x) => !skip.includes(x))) assert.ok(js(s), s);
  assert.ok(js('`Remove the ${it.label} card`') && js('`Add back the ${it.label} card`'), 'the patterns match what the code builds');
  function js(s) {
    return html.includes(s) || src('js', 'widgets.js').includes(s);
  }
});

test('the keyboard picture (.stage) can be pulled too: it is dressed with the same handles, saved with the grids and put back by Reset layout', () => {
  const js = src('js', 'widgets.js');
  const css = src('css', 'widgets.css');
  assert.match(html, /<section class="stage" aria-label="Keyboard preview">/);
  assert.match(js, /\$\('\.stage'\)/, 'finds the picture');
  assert.match(js, /all\.stage\s*=\s*\{\s*c: stage\.c, h: stage\.h\s*\}/, 'saved next to the grids');
  assert.match(js, /delete all\.stage/, 'the default size is not stored');
  assert.match(js, /moveStage\(COLS, 0\);\s*\n\s*save\(g\)/, 'Reset layout puts it back');
  assert.match(js, /closest\('\.stage\.wg-stage > \.wg-grip'\)/, 'its handles start a resize');
  assert.match(js, /readAll\(\)\.stage/, 'a saved size is applied on start');
  assert.match(css, /\.stage\[data-wsized\]/);
  assert.match(css, /\.stage\[data-hsized\]\s*\{[^}]*max-height/);
});

test('the keyboard picture keeps its own label and its controls come back when editing ends', () => {
  const js = src('js', 'widgets.js');
  assert.match(js, /it\.was = \{ label: el\.getAttribute\('aria-label'\)/);
  assert.match(js, /for \(const k of el\.children\) k\.inert = false/);
});

test('pulling is smooth: the card follows the pointer pixel by pixel, then eases into its column and row; one-step changes ease too', () => {
  const js = src('js', 'widgets.js');
  assert.match(js, /el\.style\.width = `\$\{Math\.round\(W\)\}px`/, 'a card is as wide as the pointer says while the handle is held');
  assert.match(js, /el\.style\.minHeight = `\$\{Math\.round\(H\)\}px`/, 'and as tall');
  assert.match(js, /function settleSize/, 'it eases into its column and row when let go');
  assert.match(js, /function glide\(/, 'arrow keys and Reset layout ease the size of a card too');
  assert.match(js, /id: 'wg-size'/);
  assert.match(js, /function settleStage/, 'the keyboard picture settles the same way');
  assert.match(js, /function moveStage/, 'and eases when its size changes in one step');
  assert.match(js, /it\.anim \? it\.th/, 'the cards around a card that is easing make room for the size it is going to');
  assert.match(js, /prefers-reduced-motion/, 'reduced motion still skips the easing');
});

test('a card can be removed in edit mode and added back from the tray; the choice is saved with the layout', () => {
  const js = src('js', 'widgets.js');
  const css = src('css', 'widgets.css');
  // every card gets the round "-" button (the keyboard picture does not), a press on it removes the card, Delete does the same, Enter / Space arrive as a click
  assert.match(js, /className: 'wg-remove'/);
  assert.match(js, /const MINUS = 'M7 12h10'/, 'a minus, not a cross');
  assert.match(css, /\.wg-remove \{[^}]*top: -7px;[^}]*left: 0;/, 'on the top-left corner');
  assert.match(js, /if \(it !== stage\)/, 'the keyboard picture has no x');
  assert.match(js, /e\.target\.closest\('\.wg-remove'\)/);
  assert.match(js, /e\.key === 'Delete' \|\| e\.key === 'Backspace'/);
  assert.match(js, /e\.detail === 0/, 'a keyboard press on the "-"');
  // removed cards: not drawn (data-wgone, display: none), listed in the tray, put back by pressing their button
  assert.match(js, /toggleAttribute\('data-wgone', it\.hidden\)/);
  assert.match(css, /\.wgrid > \.wg\[data-wgone\]\s*\{\s*display:\s*none\s*!important/);
  assert.match(js, /className = 'wg-tray'/);
  assert.match(js, /closest\('\.wg-chip'\)/);
  assert.match(js, /function showCard/);
  assert.match(js, /function hideCard/);
  // saved as `h: 1` on the card's entry, read back by restore(); the default arrangement has nothing removed, so nothing is stored for it
  assert.match(js, /\{ id: it\.id, c: it\.c, r: it\.r, h: 1 \}/);
  assert.match(js, /it\.hidden = !!s\.h/);
  assert.match(js, /&& !it\.hidden\)/, 'a layout with a removed card is not "the default"');
  // Reset layout brings every removed card back (the cards are hidden with an attribute; they are never taken out of the page)
  assert.match(js, /const back = g\.items\.filter\(\(it\) => it\.hidden\)/);
  // the page names the card the person circled
  assert.match(html, /data-wid="effhead"[^>]*data-wlabel="Effect description"/);
  assert.match(css, /\.wg-tray\b/);
  assert.match(css, /\.wg-remove\b/);
});

test('one corner handle changes width and height together (cards and the keyboard picture)', () => {
  const js = src('js', 'widgets.js');
  const css = src('css', 'widgets.css');
  assert.match(js, /const HANDLES = \[\{ edge: 'se', label: 'Change size' \}\]/, 'one handle, on the corner');
  assert.doesNotMatch(js, /edge: 'e'|edge: 's'/, 'the two edge bars are gone');
  assert.match(js, /d\.edge\.includes\('e'\) \? clamp\(d\.w0/, 'a card: the width follows the pointer sideways');
  assert.match(js, /d\.edge\.includes\('s'\) \? Math\.max\(0, d\.h0/, 'a card: the height follows the pointer up and down');
  assert.match(js, /setSize\(it, it\.c, d\.H != null \? d\.H : null\)/, 'a card: both are kept when the handle is let go');
  assert.match(js, /if \(d\.edge\.includes\('e'\)\) \{\s*d\.W = /, 'the picture: width');
  assert.match(js, /if \(d\.edge\.includes\('s'\)\) \{\s*d\.H = /, 'the picture: height, in the same move');
  assert.match(js, /borderBottomRightRadius/, 'the line is drawn concentric with the card\'s own corner');
  assert.match(css, /\.wg-grip \{[^}]*right: 0;[^}]*bottom: 0;[^}]*cursor: nwse-resize/, 'in the bottom-right corner');
  assert.doesNotMatch(css, /data-edge="[es]"/, 'no styles are left for the old bars');
});

test('the outline of a card in edit mode is a plain neutral colour, 3px thick, not the effect accent', () => {
  const css = src('css', 'widgets.css');
  const rules = css.match(/[^{}]*\.wg-ring\s*\{[^}]*\}/g) || [];
  assert.ok(rules.length >= 5, 'rest, focus (card and picture), lifted, resizing');
  for (const r of rules) {
    assert.match(r, /box-shadow:\s*inset 0 0 0 3px color-mix\(in srgb, var\(--text\) \d+%, transparent\)/, r.trim().slice(0, 60));
    assert.doesNotMatch(r.replace(/\/\*[\s\S]*?\*\//g, ''), /glow/, 'no accent colour in the outline');
  }
});
