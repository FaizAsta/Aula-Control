//! Vectors produced by `js/he.js`.
use aula_protocol::he::{Lighting, lighting_payload};

#[test]
fn lighting_matches_the_current_app() {
    let cases = [
        (1, false, 4, 3, 0, [1, 10, 20, 30, 255, 0, 0, 0, 0, 4, 3, 0, 0, 0, 170, 85]),
        (0, false, 4, 3, 0, [1, 0, 0, 0, 255, 0, 0, 0, 0, 4, 3, 0, 0, 0, 170, 85]),
        (8, false, 9, 5, 1, [8, 10, 20, 30, 255, 0, 0, 0, 1, 9, 5, 0, 0, 0, 170, 85]),
        (10, true, 1, 1, 1, [10, 10, 20, 30, 255, 0, 0, 0, 1, 1, 1, 1, 0, 0, 170, 85]),
        (20, false, 5, 2, 0, [20, 10, 20, 30, 255, 0, 0, 0, 1, 5, 2, 0, 0, 0, 170, 85]),
    ];
    for (mode, colorful, brightness, speed, direction, want) in cases {
        let l = Lighting { mode, rgb: [10, 20, 30], colorful, brightness, speed, direction };
        assert_eq!(lighting_payload(&l, None), want, "mode {mode}");
    }
}
