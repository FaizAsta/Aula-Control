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
    'Drag the keyboard picture to the left or right to make room beside it.',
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
  assert.match(js, /all\.stage\s*=\s*\{\s*c: stage\.c, h: stage\.h, s: stage\.side\s*\}/, 'saved next to the grids (with the side it is pushed to)');
  assert.match(js, /delete all\.stage/, 'the default size is not stored');
  assert.match(js, /moveStage\(COLS, 0, 'center'\);\s*\n\s*save\(g\)/, 'Reset layout puts it back, in the middle');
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
  assert.match(js, /\{ id: it\.id, c: it\.c, r: it\.r, \.\.\.\(it\.x && \{ x: it\.x \}\), \.\.\.\(it\.hidden && \{ h: 1 \}\) \}/);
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
  assert.match(js, /if \(d\.edge\.includes\('s'\)\) d\.H = /, 'the picture: height, in the same move');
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

test('a narrow keyboard picture can be pushed to the left or the right and joins the grid there, so the cards that fit fill the room beside it', () => {
  const js = src('js', 'widgets.js');
  const css = src('css', 'widgets.css');
  // the side is part of the picture's saved size; an old save without it is "centre"; a full-width picture has no side
  assert.match(js, /const SIDES = \['start', 'end'\]/);
  assert.match(js, /setStage\(savedStage\.c, savedStage\.h, savedStage\.s\)/, 'a saved side is applied on start');
  assert.match(js, /stage\.side = stage\.c < COLS && SIDES\.includes\(side\) \? side : 'center'/);
  // it is moved into the grid (first in the order, in the columns at its side) only while the Lighting grid is on screen, and goes back otherwise
  assert.match(js, /function placeStage\(\)/);
  assert.match(js, /g\.el\.prepend\(el\)/, 'first card of the grid');
  assert.match(js, /el\.style\.order = '-1'/);
  assert.match(js, /COLS - stage\.c \+ 1 : 1\} \/ span \$\{stage\.c\}/, 'columns at its side');
  assert.match(js, /parent\.insertBefore\(el, next/, 'back above the cards on the other pages');
  assert.match(js, /placeStage\(\); \/\/ the picture joins the grid/, 'sync() decides it on every page change');
  assert.match(js, /!oneColumn\.matches/, 'not in a one-column window: there is no room beside it');
  // in the grid it asks for its rows like a card, so the cards pack around it
  assert.match(js, /the keyboard picture pushed to one side: it asks for its rows like a card does/);
  assert.match(js, /g\.ro\.observe\(el\)/);
  // moving it: drag (the body of the picture), the arrow keys, and Reset layout
  assert.match(js, /kind: 'stagedrag'/);
  assert.match(js, /closest\('\.stage\.wg-stage'\)/);
  assert.match(js, /if \(p\.it === stage\) startStageDrag\(p, e\)/);
  assert.match(js, /\/\^Arrow\(Left\|Right\)\$\/\.test\(e\.key\)/);
  assert.match(js, /function dropStage/);
  assert.match(js, /id: 'wg-move'/, 'it slides to its new place');
  // a card dragged over the room beside the picture goes to the front of the order
  assert.match(js, /the room beside the picture: the card goes in front of the others/);
  // right-to-left languages: left and right are decided on the screen, the saved side is "start" / "end"
  assert.match(js, /getComputedStyle\(document\.documentElement\)\.direction === 'rtl'/);
  // the picture is not moved in the DOM except by placeStage and the undockStage it calls (and never by the card code)
  assert.match(js, /\} else undockStage\(\);/, 'placeStage puts it back through undockStage');
  assert.doesNotMatch(js.replace(/function placeStage[\s\S]*?\n  \}\n/, '').replace(/function undockStage[\s\S]*?\n  \}\n/, ''), /(prepend|insertBefore|appendChild)\(\s*(el|stage\.el)\b/);
  // the style sheet: the grid card rules, the edge it sits at on the other pages, the handle on the free corner
  assert.match(css, /\.wgrid > \.stage\[data-wdock\]\s*\{[^}]*width: 100%/, 'its columns, not auto: an end-aligned box does not stretch');
  assert.match(css, /\.stage\[data-wsized\]\[data-wside=\"start\"\]\s*\{\s*margin-inline: 0 auto/);
  assert.match(css, /\.stage\[data-wsized\]\[data-wside=\"end\"\]\s*\{\s*margin-inline: auto 0/);
  assert.match(css, /\.stage\[data-wflip\] > \.wg-grip\s*\{[^}]*left: 0/);
  // the hint line that says so is only there while the picture is narrower than the page
  assert.match(js, /hintStage\.hidden = !\(stage\.c < COLS\)/);
});

// ------------------------------------------------------------------ the F75 Max and the F75 HE

test('the F75 Max and F75 HE Lighting page is a grid of cards too, one saved layout per keyboard', () => {
  const ui = src('js', 'max-ui.js');
  assert.match(ui, /el\('div', \{ class: 'split wgrid', 'data-wgrid': `lighting-\$\{FAM\.id\}` \}/, 'grid "lighting-max" or "lighting-he"');
  assert.match(ui, /node\.classList\.add\('wg'\)/);
  assert.match(ui, /Object\.assign\(node\.dataset, \{ wid: id, wc, wmin, wlabel: label \}\)/, 'every card has a name, a width, a narrowest width and a label');
  const cards = [...ui.matchAll(/card\((?:screenCard\.)?(\w+), '(\w+)', (\d+), (\d+), '([^']+)'\)/g)];
  assert.deepEqual(cards.map((m) => m[2]), ['effhead', 'effects', 'bright', 'speed', 'dir', 'color', 'apply', 'cover', 'gif']);
  for (const [, , id, wc, wmin] of cards) assert.ok(+wmin >= 1 && +wmin <= +wc && +wc <= 12, `${id}: widths`);
  // the cards the fx panels and the Max screen file hand out are still groups with a .field inside (widgets.css hides a card with no visible .field)
  assert.match(ui, /fields\.map\(\(f\) => el\('div', \{ class: 'group' \}, f\)\)/);
  assert.match(ui, /const effectsBlock = el\('div', \{ class: 'block' \}/);
});

test('widgets.js finds the grids of the F75 Max / F75 HE page when it is built and lets go of them when it is taken down', () => {
  const js = src('js', 'widgets.js');
  const ui = src('js', 'max-ui.js');
  assert.match(js, /function scan\(\)/);
  assert.match(js, /if \(!g\.el\.isConnected\) drop\(g\)/, 'a grid that left the page is dropped');
  assert.match(js, /new MutationObserver\(scan\)\.observe\(maxRoot, \{ childList: true \}\)/, 'the page is built into #maxRoot');
  assert.match(js, /watch\.observe\(maxRoot, \{ attributes: true, attributeFilter: \['hidden'\], subtree: true \}\)/, 'its sections switch by [hidden]');
  assert.match(js, /attributeFilter: \['data-screen', 'data-family', 'data-max-view'\]/);
  assert.doesNotMatch(js, /if \(!grids\.length\) return;/, 'no grid at start is fine: the Max page comes later');
  assert.match(js, /scroller: el\.closest\('\.panels, #maxRoot'\)/, 'dragging scrolls the Max screen too');
  assert.match(js, /g\.ro\.disconnect\(\)/);
  // the keyboard picture must not be lost with a page it was moved into
  assert.match(js, /function letGo\(\)/);
  assert.match(js, /window\.AulaWidgets = \{[^}]*\bscan\b[^}]*\bletGo\b[^}]*\}/);
  assert.equal((ui.match(/window\.AulaWidgets\.letGo\(\)/g) || []).length, 2, 'before build() and unbuild() empty #maxRoot');
  for (const m of ui.matchAll(/window\.AulaWidgets\.letGo\(\);[^\n]*\n\s*root\.textContent = '';/g)) assert.ok(m[0]);
});

test('an effect header in a card of its own has no space under it, on every keyboard', () => {
  const css = src('css', 'widgets.css');
  assert.match(css, /\.wgrid > \.block\.wg > \.eff-top:only-child \{ margin-bottom: 0; \}/);
});

test('the names of the new cards are translated into Russian and Arabic', () => {
  for (const f of ['i18n-ru.js', 'i18n-ar.js']) {
    const dict = src('js', f);
    for (const s of ['Lighting effects', 'Lighting controls', 'Screen cover', 'Custom GIF']) assert.ok(dict.includes(JSON.stringify(s) + ':'), `${f}: ${s}`);
  }
});

test('each card has a column of its own, so a custom effect changing the heights cannot send it across the page', () => {
  const js = src('js', 'widgets.js');
  assert.match(js, /it\.x \? `\$\{Math\.min\(it\.x, COLS \+ 1 - it\.c\)\} \/ span \$\{it\.c\}`/);
  for (const f of ['moveTo', 'setSize', 'hideCard', 'showCard']) assert.match(js, new RegExp(`function ${f}\\([^)]*\\) \\{\\s*free\\(\\);`), f);
});

