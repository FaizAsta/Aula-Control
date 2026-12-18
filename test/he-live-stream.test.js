// Music rhythm on the F75 HE through the live command (0x32), and the way back to the per-key table without it.
const test = require('node:test');
const assert = require('node:assert');
const H = require('../src/js/he.js');

async function setup(opts) {
  const sim = new H.SimKeyboard({ latencyMs: 1, ...opts });
  const s = new H.HeSession({ hid: { getDevices: async () => [sim] }, storage: { getItem: () => null, setItem() {} }, waitMs: 100 });
  await s.scan();
  await s.liveStart();
  sim.log.length = 0;
  return { sim, s };
}
const picture = (v) => new Map(H.keyLayout().map((k) => [k.led, [v, 0, 255 - v]]));
const count = (sim, cmd) => sim.log.filter((e) => e[0] === cmd).length;

for (const [name, frame] of [['cable', 64], ['dongle', 32]]) {
  test(`${name}: pictures go through 0x32 and the stored table is not written again`, async () => {
    const { sim, s } = await setup({ frame, stream: true });
    await s.liveFrame(picture(10));
    assert.equal(s.liveStreaming, true);
    await s.liveFrame(picture(200));
    assert.equal(count(sim, 0x24), 0);
    assert.ok(count(sim, 0x32) > 0);
    const keys = H.keyLayout().length;
    assert.deepEqual([...sim.liveData.slice(keys * 4, keys * 4 + 2)], [0xaa, 0x55]);
    assert.deepEqual([...sim.liveData.slice(1, 4)], [200, 0, 55]);
    assert.equal(s.liveStats().mode, 'live');
    assert.deepEqual(sim.unsafe, []);
    await s.liveStop();
  });
}

test('an unchanged picture is still sent through 0x32', async () => {
  const { sim, s } = await setup({ stream: true });
  await s.liveFrame(picture(10));
  const after = count(sim, 0x32);
  await s.liveFrame(picture(10));
  assert.equal(count(sim, 0x32), after * 2);
});

test('a keyboard that says nothing to 0x32 gets the same picture through the per-key table, and is not asked again', async () => {
  const { sim, s } = await setup({ stream: false });
  const res = await s.liveFrame(picture(10));
  assert.equal(res.ok, true);
  assert.equal(s.liveStreaming, false);
  assert.ok(count(sim, 0x24) > 0);
  assert.deepEqual([...sim.keys.slice(5, 8)], [10, 0, 245]); // key 1
  const asked = count(sim, 0x32);
  await s.liveFrame(picture(200));
  assert.equal(count(sim, 0x32), asked);
  assert.equal(s.liveStats().refused, true);
});

test('a keyboard that goes quiet in the middle of a live stream is reported', async () => {
  const { sim, s } = await setup({ stream: true });
  await s.liveFrame(picture(10));
  sim.answers = false;
  let last;
  for (let i = 0; i < 8; i++) last = await s.liveFrame(picture(20 + i));
  assert.equal(last.ok, false);
});
