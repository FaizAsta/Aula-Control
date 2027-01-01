//! Golden vectors: the expected bytes were produced by running the current app's
//! JavaScript (`protocol.js`), so these tests prove the Rust bytes are the same.
//! Generated; do not edit by hand.

use aula_protocol::f75::*;
use std::collections::HashMap;

fn hex(b: &[u8]) -> String {
    b.iter().map(|x| format!("{x:02x}")).collect()
}

fn unhex(s: &str) -> Vec<u8> {
    (0..s.len() / 2)
        .map(|i| u8::from_str_radix(&s[2 * i..2 * i + 2], 16).unwrap())
        .collect()
}

fn trimmed(b: &[u8]) -> String {
    let mut n = b.len();
    while n > 0 && b[n - 1] == 0 {
        n -= 1;
    }
    hex(&b[..n])
}

fn seq(n: usize, k: usize, o: usize) -> Vec<u8> {
    (0..n).map(|i| ((i * k + o) & 255) as u8).collect()
}

fn join(c: [u8; 3]) -> String {
    format!("{},{},{}", c[0], c[1], c[2])
}

const PACKETS: &[(u8, u8, u8, u8, &str, &str)] = &[
    (4, 1, 0, 4, "", "130401000400000000000000000000000000001c"),
    (
        68,
        3,
        1,
        14,
        "0102030405060708090a0b0c0d0e",
        "134403010e0102030405060708090a0b0c0d0ed2",
    ),
    (
        10,
        1,
        0,
        4,
        "07",
        "130a010004070000000000000000000000000029",
    ),
    (
        65,
        255,
        255,
        255,
        "c8c9cacbcccdcecfd0d1d2d3d4d5d6d7d8d9dadb",
        "1341ffffffc8c9cacbcccdcecfd0d1d2d3d4d59c",
    ),
    (
        136,
        2,
        0,
        16,
        "ffffff",
        "1388020010ffffff0000000000000000000000aa",
    ),
    (
        1,
        127,
        3,
        46,
        "050e172029323b444d56",
        "13017f032e050e172029323b444d56000000008b",
    ),
];

const NORMALIZE: &[(&str, &str)] = &[
    (
        "130104070a0d101316191c1f2225282b2e313437",
        "130104070a0d101316191c1f2225282b2e313437",
    ),
    ("0104070a0d101316191c1f2225282b2e3134373a", "null"),
    (
        "02070c11161b20252a2f34393e43484d52575c",
        "1302070c11161b20252a2f34393e43484d52575c",
    ),
    ("000102030405060708090a0b0c0d0e0f1011", "null"),
    ("000102030405060708090a0b0c0d0e0f1011121314", "null"),
    (
        "13000102030405060708090a0b0c0d0e0f1011",
        "1313000102030405060708090a0b0c0d0e0f1011",
    ),
];

const FRAGMENTS: &[(&str, &str)] = &[
    (
        "134403010e0102030405060708090a0b0c0d0ed2",
        "68|0|3|1|0|14|0102030405060708090a0b0c0d0e",
    ),
    (
        "13c4830225090b0d0f11131517191b1d1f2123b5",
        "68|1|3|2|2|5|090b0d0f11",
    ),
    (
        "130a010004070000000000000000000000000029",
        "10|0|1|0|0|4|07000000",
    ),
    (
        "13418000ff030a11181f262d343b424950575e7a",
        "65|1|0|0|15|14|030a11181f262d343b424950575e",
    ),
];

const CHUNKS: &[(usize, &str)] = &[
    (0, ""),
    (1, "1"),
    (13, "13"),
    (14, "14"),
    (15, "14,1"),
    (28, "14,14"),
    (29, "14,14,1"),
    (100, "14,14,14,14,14,14,14,2"),
];

const JOIN: &[(usize, &str, &str)] = &[
    (3, "0:0102,1:03,2:0405", "1|0102030405"),
    (3, "0:0102,2:0405", "0|01020405"),
    (0, "", "0|"),
    (2, "1:ff", "0|ff"),
];

/// (command, size, data length, step, offset, layer, expected)
const FEATURE_BUILD: &[(u8, u16, usize, usize, usize, u8, &str)] = &[
    (4, 128, 0, 1, 0, 0, "06040000010080"),
    (132, 128, 0, 1, 0, 0, "06840000010080"),
    (3, 512, 8, 1, 1, 2, "06030200010000020102030405060708"),
    (
        6,
        378,
        378,
        3,
        1,
        0,
        "0606000001007a010104070a0d101316191c1f2225282b2e3134373a3d404346494c4f5255585b5e6164676a6d707376797c7f8285888b8e9194979a9da0a3a6a9acafb2b5b8bbbec1c4c7cacdd0d3d6d9dcdfe2e5e8ebeef1f4f7fafd000306090c0f1215181b1e2124272a2d303336393c3f4245484b4e5154575a5d606366696c6f7275787b7e8184878a8d909396999c9fa2a5a8abaeb1b4b7babdc0c3c6c9cccfd2d5d8dbdee1e4e7eaedf0f3f6f9fcff0205080b0e1114171a1d202326292c2f3235383b3e4144474a4d505356595c5f6265686b6e7174777a7d808386898c8f9295989b9ea1a4a7aaadb0b3b6b9bcbfc2c5c8cbced1d4d7dadde0e3e6e9eceff2f5f8fbfe0104070a0d101316191c1f2225282b2e3134373a3d404346494c4f5255585b5e6164676a6d707376797c7f8285888b8e9194979a9da0a3a6a9acafb2b5b8bbbec1c4c7cacdd0d3d6d9dcdfe2e5e8ebeef1f4f7fafd000306090c0f1215181b1e2124272a2d303336393c3f4245484b4e5154575a5d606366696c",
    ),
    (
        10,
        512,
        512,
        1,
        0,
        0,
        "060a000001000002000102030405060708090a0b0c0d0e0f101112131415161718191a1b1c1d1e1f202122232425262728292a2b2c2d2e2f303132333435363738393a3b3c3d3e3f404142434445464748494a4b4c4d4e4f505152535455565758595a5b5c5d5e5f606162636465666768696a6b6c6d6e6f707172737475767778797a7b7c7d7e7f808182838485868788898a8b8c8d8e8f909192939495969798999a9b9c9d9e9fa0a1a2a3a4a5a6a7a8a9aaabacadaeafb0b1b2b3b4b5b6b7b8b9babbbcbdbebfc0c1c2c3c4c5c6c7c8c9cacbcccdcecfd0d1d2d3d4d5d6d7d8d9dadbdcdddedfe0e1e2e3e4e5e6e7e8e9eaebecedeeeff0f1f2f3f4f5f6f7f8f9fafbfcfdfeff000102030405060708090a0b0c0d0e0f101112131415161718191a1b1c1d1e1f202122232425262728292a2b2c2d2e2f303132333435363738393a3b3c3d3e3f404142434445464748494a4b4c4d4e4f505152535455565758595a5b5c5d5e5f606162636465666768696a6b6c6d6e6f707172737475767778797a7b7c7d7e7f808182838485868788898a8b8c8d8e8f909192939495969798999a9b9c9d9e9fa0a1a2a3a4a5a6a7a8a9aaabacadaeafb0b1b2b3b4b5b6b7b8b9babbbcbdbebfc0c1c2c3c4c5c6c7c8c9cacbcccdcecfd0d1d2d3d4d5d6d7d8d9dadbdcdddedfe0e1e2e3e4e5e6e7e8e9eaebecedeeeff0f1f2f3f4f5f6f7f8f9fafbfcfdfeff",
    ),
    (10, 512, 513, 1, 0, 0, "ERR"),
];

const FEATURE_PARSE: &[&str] = &[
    "132|128|03080d12171c21262b30353a3f44494e53585d62676c71767b80#128#14656",
    "132|128|03080d12171c21262b30353a3f44494e53585d62676c71767b80#128#14656",
    "134|378|01080f161d242b323940474e555c636a71787f868d949ba2a9b0#378#47053",
    "null",
    "null",
    "132|0|090909#3#27",
    "132|16|090909#3#27",
];

const LED: &[&str] = &[
    "030a11181f262d343b420150575e656c737a81888f969da40cb2b9c0c7ced5dce3eaf1f8ff060d141b222930373e454c535a61686f767d848b920736a7aeb5bcc3cad1d8dfe6edf4fb020910171e252c333a41484f565d646b727980878e959ca3aab1b8bfc6cdd4dbe2e9f0f7fe050c131a21282f363d444b525960676e5aa5|030a11181f262d343b000150015e656c737a81888f969da40cb2b9c0c7ced5dce3eaf1f8ff060d141b222930373e454c535a61686f767d848b920736a7aeb5bcc3cad1d8dfe6edf4fb020910171e252c333a41484f565d646b727980878e959ca3aab1b8bfc6cdd4dbe2e9f0f7fe050c131a21282f363d444b525960676e5aa5|030a11181f262d343b000150575e656c737a81888f969da40cb2b9c0c7ced5dce3eaf1f8ff060d141b222930373e454c535a61686f767d848b920736a7aeb5bcc3cad1d8dfe6edf4fb020910171e252c333a41484f565d646b727980878e959ca3aab1b8bfc6cdd4dbe2e9f0f7fe050c131a21282f363d444b525960676e5aa5|7|3|6|6|0|0",
    "030a11181f262d343b420250575e656c737a81888f969da40cb2b9c0c7ced5dce3eaf1f8ff060d141b222930373e454c535a61686f767d848b9299a00736b5bcc3cad1d8dfe6edf4fb020910171e252c333a41484f565d646b727980878e959ca3aab1b8bfc6cdd4dbe2e9f0f7fe050c131a21282f363d444b525960676e5aa5|030a11181f262d343b000250015e656c737a81888f969da40cb2b9c0c7ced5dce3eaf1f8ff060d141b222930373e454c535a61686f767d848b9299a00736b5bcc3cad1d8dfe6edf4fb020910171e252c333a41484f565d646b727980878e959ca3aab1b8bfc6cdd4dbe2e9f0f7fe050c131a21282f363d444b525960676e5aa5|030a11181f262d343b000250575e656c737a81888f969da40cb2b9c0c7ced5dce3eaf1f8ff060d141b222930373e454c535a61686f767d848b9299a00736b5bcc3cad1d8dfe6edf4fb020910171e252c333a41484f565d646b727980878e959ca3aab1b8bfc6cdd4dbe2e9f0f7fe050c131a21282f363d444b525960676e5aa5|7|3|6|6|0|0",
    "030a11181f262d343b420350575e656c737a81888f969da40cb2b9c0c7ced5dce3eaf1f8ff060d141b222930373e454c535a61686f767d848b9299a0a7ae0737c3cad1d8dfe6edf4fb020910171e252c333a41484f565d646b727980878e959ca3aab1b8bfc6cdd4dbe2e9f0f7fe050c131a21282f363d444b525960676e5aa5|030a11181f262d343b000350015e656c737a81888f969da40cb2b9c0c7ced5dce3eaf1f8ff060d141b222930373e454c535a61686f767d848b9299a0a7ae0737c3cad1d8dfe6edf4fb020910171e252c333a41484f565d646b727980878e959ca3aab1b8bfc6cdd4dbe2e9f0f7fe050c131a21282f363d444b525960676e5aa5|030a11181f262d343b000350575e656c737a81888f969da40cb2b9c0c7ced5dce3eaf1f8ff060d141b222930373e454c535a61686f767d848b9299a0a7ae0737c3cad1d8dfe6edf4fb020910171e252c333a41484f565d646b727980878e959ca3aab1b8bfc6cdd4dbe2e9f0f7fe050c131a21282f363d444b525960676e5aa5|7|3|7|7|0|0",
    "030a11181f262d343b420450575e656c737a81888f969da40cb2b9c0c7ced5dce3eaf1f8ff060d141b222930373e454c535a61686f767d848b9299a0a7aeb5bc0736d1d8dfe6edf4fb020910171e252c333a41484f565d646b727980878e959ca3aab1b8bfc6cdd4dbe2e9f0f7fe050c131a21282f363d444b525960676e5aa5|030a11181f262d343b000450015e656c737a81888f969da40cb2b9c0c7ced5dce3eaf1f8ff060d141b222930373e454c535a61686f767d848b9299a0a7aeb5bc0736d1d8dfe6edf4fb020910171e252c333a41484f565d646b727980878e959ca3aab1b8bfc6cdd4dbe2e9f0f7fe050c131a21282f363d444b525960676e5aa5|030a11181f262d343b000450575e656c737a81888f969da40cb2b9c0c7ced5dce3eaf1f8ff060d141b222930373e454c535a61686f767d848b9299a0a7aeb5bc0736d1d8dfe6edf4fb020910171e252c333a41484f565d646b727980878e959ca3aab1b8bfc6cdd4dbe2e9f0f7fe050c131a21282f363d444b525960676e5aa5|7|3|6|6|0|0",
    "030a11181f262d343b420550575e656c737a81888f969da40cb2b9c0c7ced5dce3eaf1f8ff060d141b222930373e454c535a61686f767d848b9299a0a7aeb5bcc3ca0736dfe6edf4fb020910171e252c333a41484f565d646b727980878e959ca3aab1b8bfc6cdd4dbe2e9f0f7fe050c131a21282f363d444b525960676e5aa5|030a11181f262d343b000550015e656c737a81888f969da40cb2b9c0c7ced5dce3eaf1f8ff060d141b222930373e454c535a61686f767d848b9299a0a7aeb5bcc3ca0736dfe6edf4fb020910171e252c333a41484f565d646b727980878e959ca3aab1b8bfc6cdd4dbe2e9f0f7fe050c131a21282f363d444b525960676e5aa5|030a11181f262d343b000550575e656c737a81888f969da40cb2b9c0c7ced5dce3eaf1f8ff060d141b222930373e454c535a61686f767d848b9299a0a7aeb5bcc3ca0736dfe6edf4fb020910171e252c333a41484f565d646b727980878e959ca3aab1b8bfc6cdd4dbe2e9f0f7fe050c131a21282f363d444b525960676e5aa5|7|3|6|6|0|0",
    "030a11181f262d343b420650575e656c737a81888f969da40cb2b9c0c7ced5dce3eaf1f8ff060d141b222930373e454c535a61686f767d848b9299a0a7aeb5bcc3cad1d80736edf4fb020910171e252c333a41484f565d646b727980878e959ca3aab1b8bfc6cdd4dbe2e9f0f7fe050c131a21282f363d444b525960676e5aa5|030a11181f262d343b000650015e656c737a81888f969da40cb2b9c0c7ced5dce3eaf1f8ff060d141b222930373e454c535a61686f767d848b9299a0a7aeb5bcc3cad1d80736edf4fb020910171e252c333a41484f565d646b727980878e959ca3aab1b8bfc6cdd4dbe2e9f0f7fe050c131a21282f363d444b525960676e5aa5|030a11181f262d343b000650575e656c737a81888f969da40cb2b9c0c7ced5dce3eaf1f8ff060d141b222930373e454c535a61686f767d848b9299a0a7aeb5bcc3cad1d80736edf4fb020910171e252c333a41484f565d646b727980878e959ca3aab1b8bfc6cdd4dbe2e9f0f7fe050c131a21282f363d444b525960676e5aa5|7|3|6|6|0|0",
    "030a11181f262d343b420750575e656c737a81888f969da40cb2b9c0c7ced5dce3eaf1f8ff060d141b222930373e454c535a61686f767d848b9299a0a7aeb5bcc3cad1d8dfe60736fb020910171e252c333a41484f565d646b727980878e959ca3aab1b8bfc6cdd4dbe2e9f0f7fe050c131a21282f363d444b525960676e5aa5|030a11181f262d343b000750015e656c737a81888f969da40cb2b9c0c7ced5dce3eaf1f8ff060d141b222930373e454c535a61686f767d848b9299a0a7aeb5bcc3cad1d8dfe60736fb020910171e252c333a41484f565d646b727980878e959ca3aab1b8bfc6cdd4dbe2e9f0f7fe050c131a21282f363d444b525960676e5aa5|030a11181f262d343b000750575e656c737a81888f969da40cb2b9c0c7ced5dce3eaf1f8ff060d141b222930373e454c535a61686f767d848b9299a0a7aeb5bcc3cad1d8dfe60736fb020910171e252c333a41484f565d646b727980878e959ca3aab1b8bfc6cdd4dbe2e9f0f7fe050c131a21282f363d444b525960676e5aa5|7|3|6|6|0|0",
    "030a11181f262d343b420850575e656c737a81888f969da40cb2b9c0c7ced5dce3eaf1f8ff060d141b222930373e454c535a61686f767d848b9299a0a7aeb5bcc3cad1d8dfe6edf407360910171e252c333a41484f565d646b727980878e959ca3aab1b8bfc6cdd4dbe2e9f0f7fe050c131a21282f363d444b525960676e5aa5|030a11181f262d343b000850015e656c737a81888f969da40cb2b9c0c7ced5dce3eaf1f8ff060d141b222930373e454c535a61686f767d848b9299a0a7aeb5bcc3cad1d8dfe6edf407360910171e252c333a41484f565d646b727980878e959ca3aab1b8bfc6cdd4dbe2e9f0f7fe050c131a21282f363d444b525960676e5aa5|030a11181f262d343b000850575e656c737a81888f969da40cb2b9c0c7ced5dce3eaf1f8ff060d141b222930373e454c535a61686f767d848b9299a0a7aeb5bcc3cad1d8dfe6edf407360910171e252c333a41484f565d646b727980878e959ca3aab1b8bfc6cdd4dbe2e9f0f7fe050c131a21282f363d444b525960676e5aa5|7|3|6|6|0|0",
    "030a11181f262d343b420a50575e656c737a81888f969da40cb2b9c0c7ced5dce3eaf1f8ff060d141b222930373e454c535a61686f767d848b9299a0a7aeb5bcc3cad1d8dfe6edf4fb0209100736252c333a41484f565d646b727980878e959ca3aab1b8bfc6cdd4dbe2e9f0f7fe050c131a21282f363d444b525960676e5aa5|030a11181f262d343b000a50015e656c737a81888f969da40cb2b9c0c7ced5dce3eaf1f8ff060d141b222930373e454c535a61686f767d848b9299a0a7aeb5bcc3cad1d8dfe6edf4fb0209100736252c333a41484f565d646b727980878e959ca3aab1b8bfc6cdd4dbe2e9f0f7fe050c131a21282f363d444b525960676e5aa5|030a11181f262d343b000a50575e656c737a81888f969da40cb2b9c0c7ced5dce3eaf1f8ff060d141b222930373e454c535a61686f767d848b9299a0a7aeb5bcc3cad1d8dfe6edf4fb0209100736252c333a41484f565d646b727980878e959ca3aab1b8bfc6cdd4dbe2e9f0f7fe050c131a21282f363d444b525960676e5aa5|7|3|6|6|0|0",
    "030a11181f262d343b420b50575e656c737a81888f969da40cb2b9c0c7ced5dce3eaf1f8ff060d141b222930373e454c535a61686f767d848b9299a0a7aeb5bcc3cad1d8dfe6edf4fb020910171e0736333a41484f565d646b727980878e959ca3aab1b8bfc6cdd4dbe2e9f0f7fe050c131a21282f363d444b525960676e5aa5|030a11181f262d343b000b50015e656c737a81888f969da40cb2b9c0c7ced5dce3eaf1f8ff060d141b222930373e454c535a61686f767d848b9299a0a7aeb5bcc3cad1d8dfe6edf4fb020910171e0736333a41484f565d646b727980878e959ca3aab1b8bfc6cdd4dbe2e9f0f7fe050c131a21282f363d444b525960676e5aa5|030a11181f262d343b000b50575e656c737a81888f969da40cb2b9c0c7ced5dce3eaf1f8ff060d141b222930373e454c535a61686f767d848b9299a0a7aeb5bcc3cad1d8dfe6edf4fb020910171e0736333a41484f565d646b727980878e959ca3aab1b8bfc6cdd4dbe2e9f0f7fe050c131a21282f363d444b525960676e5aa5|7|3|6|6|0|0",
    "030a11181f262d343b420c50575e656c737a81888f969da40cb2b9c0c7ced5dce3eaf1f8ff060d141b222930373e454c535a61686f767d848b9299a0a7aeb5bcc3cad1d8dfe6edf4fb020910171e252c073641484f565d646b727980878e959ca3aab1b8bfc6cdd4dbe2e9f0f7fe050c131a21282f363d444b525960676e5aa5|030a11181f262d343b000c50015e656c737a81888f969da40cb2b9c0c7ced5dce3eaf1f8ff060d141b222930373e454c535a61686f767d848b9299a0a7aeb5bcc3cad1d8dfe6edf4fb020910171e252c073641484f565d646b727980878e959ca3aab1b8bfc6cdd4dbe2e9f0f7fe050c131a21282f363d444b525960676e5aa5|030a11181f262d343b000c50575e656c737a81888f969da40cb2b9c0c7ced5dce3eaf1f8ff060d141b222930373e454c535a61686f767d848b9299a0a7aeb5bcc3cad1d8dfe6edf4fb020910171e252c073641484f565d646b727980878e959ca3aab1b8bfc6cdd4dbe2e9f0f7fe050c131a21282f363d444b525960676e5aa5|7|3|6|6|0|0",
    "030a11181f262d343b420d50575e656c737a81888f969da40cb2b9c0c7ced5dce3eaf1f8ff060d141b222930373e454c535a61686f767d848b9299a0a7aeb5bcc3cad1d8dfe6edf4fb020910171e252c333a07364f565d646b727980878e959ca3aab1b8bfc6cdd4dbe2e9f0f7fe050c131a21282f363d444b525960676e5aa5|030a11181f262d343b000d50015e656c737a81888f969da40cb2b9c0c7ced5dce3eaf1f8ff060d141b222930373e454c535a61686f767d848b9299a0a7aeb5bcc3cad1d8dfe6edf4fb020910171e252c333a07364f565d646b727980878e959ca3aab1b8bfc6cdd4dbe2e9f0f7fe050c131a21282f363d444b525960676e5aa5|030a11181f262d343b000d50575e656c737a81888f969da40cb2b9c0c7ced5dce3eaf1f8ff060d141b222930373e454c535a61686f767d848b9299a0a7aeb5bcc3cad1d8dfe6edf4fb020910171e252c333a07364f565d646b727980878e959ca3aab1b8bfc6cdd4dbe2e9f0f7fe050c131a21282f363d444b525960676e5aa5|7|3|6|6|0|0",
    "030a11181f262d343b420f50575e656c737a81888f969da40cb2b9c0c7ced5dce3eaf1f8ff060d141b222930373e454c535a61686f767d848b9299a0a7aeb5bcc3cad1d8dfe6edf4fb020910171e252c333a41484f5607376b727980878e959ca3aab1b8bfc6cdd4dbe2e9f0f7fe050c131a21282f363d444b525960676e5aa5|030a11181f262d343b000f50015e656c737a81888f969da40cb2b9c0c7ced5dce3eaf1f8ff060d141b222930373e454c535a61686f767d848b9299a0a7aeb5bcc3cad1d8dfe6edf4fb020910171e252c333a41484f5607376b727980878e959ca3aab1b8bfc6cdd4dbe2e9f0f7fe050c131a21282f363d444b525960676e5aa5|030a11181f262d343b000f50575e656c737a81888f969da40cb2b9c0c7ced5dce3eaf1f8ff060d141b222930373e454c535a61686f767d848b9299a0a7aeb5bcc3cad1d8dfe6edf4fb020910171e252c333a41484f5607376b727980878e959ca3aab1b8bfc6cdd4dbe2e9f0f7fe050c131a21282f363d444b525960676e5aa5|7|3|7|7|0|0",
    "030a11181f262d343b421050575e656c737a81888f969da40cb2b9c0c7ced5dce3eaf1f8ff060d141b222930373e454c535a61686f767d848b9299a0a7aeb5bcc3cad1d8dfe6edf4fb020910171e252c333a41484f565d6407377980878e959ca3aab1b8bfc6cdd4dbe2e9f0f7fe050c131a21282f363d444b525960676e5aa5|030a11181f262d343b001050015e656c737a81888f969da40cb2b9c0c7ced5dce3eaf1f8ff060d141b222930373e454c535a61686f767d848b9299a0a7aeb5bcc3cad1d8dfe6edf4fb020910171e252c333a41484f565d6407377980878e959ca3aab1b8bfc6cdd4dbe2e9f0f7fe050c131a21282f363d444b525960676e5aa5|030a11181f262d343b001050575e656c737a81888f969da40cb2b9c0c7ced5dce3eaf1f8ff060d141b222930373e454c535a61686f767d848b9299a0a7aeb5bcc3cad1d8dfe6edf4fb020910171e252c333a41484f565d6407377980878e959ca3aab1b8bfc6cdd4dbe2e9f0f7fe050c131a21282f363d444b525960676e5aa5|7|3|7|7|0|0",
    "030a11181f262d343b421150575e656c737a81888f969da40cb2b9c0c7ced5dce3eaf1f8ff060d141b222930373e454c535a61686f767d848b9299a0a7aeb5bcc3cad1d8dfe6edf4fb020910171e252c333a41484f565d646b720737878e959ca3aab1b8bfc6cdd4dbe2e9f0f7fe050c131a21282f363d444b525960676e5aa5|030a11181f262d343b001150015e656c737a81888f969da40cb2b9c0c7ced5dce3eaf1f8ff060d141b222930373e454c535a61686f767d848b9299a0a7aeb5bcc3cad1d8dfe6edf4fb020910171e252c333a41484f565d646b720737878e959ca3aab1b8bfc6cdd4dbe2e9f0f7fe050c131a21282f363d444b525960676e5aa5|030a11181f262d343b001150575e656c737a81888f969da40cb2b9c0c7ced5dce3eaf1f8ff060d141b222930373e454c535a61686f767d848b9299a0a7aeb5bcc3cad1d8dfe6edf4fb020910171e252c333a41484f565d646b720737878e959ca3aab1b8bfc6cdd4dbe2e9f0f7fe050c131a21282f363d444b525960676e5aa5|7|3|7|7|0|0",
    "030a11181f262d343b421550575e656c737a81888f969da40cb2b9c0c7ced5dce3eaf1f8ff060d141b222930373e454c535a61686f767d848b9299a0a7aeb5bcc3cad1d8dfe6edf4fb020910171e252c333a41484f565d646b727980878e0736a3aa07b8bfc6cdd4dbe2e9f0f7fe050c131a21282f363d444b525960676e5aa5|030a11181f262d343b011550015e656c737a81888f969da40cb2b9c0c7ced5dce3eaf1f8ff060d141b222930373e454c535a61686f767d848b9299a0a7aeb5bcc3cad1d8dfe6edf4fb020910171e252c333a41484f565d646b727980878e0736a3aa07b8bfc6cdd4dbe2e9f0f7fe050c131a21282f363d444b525960676e5aa5|030a11181f262d343b001550575e656c737a81888f969da40cb2b9c0c7ced5dce3eaf1f8ff060d141b222930373e454c535a61686f767d848b9299a0a7aeb5bcc3cad1d8dfe6edf4fb020910171e252c333a41484f565d646b727980878e0736a3aa07b8bfc6cdd4dbe2e9f0f7fe050c131a21282f363d444b525960676e5aa5|7|3|6|6|0|0",
    "030a11181f262d343b420050575e656c737a81888f969da40cb2b9c0c7ced5dce3eaf1f8ff060d141b222930373e454c535a61686f767d848b9299a0a7aeb5bcc3cad1d8dfe6edf4fb020910171e252c333a41484f565d646b727980878e959ca3aab1b8bfc6cdd4dbe2e9f0f7fe050c131a21282f363d444b525960676e5aa5|030a11181f262d343b000050015e656c737a81888f969da40cb2b9c0c7ced5dce3eaf1f8ff060d141b222930373e454c535a61686f767d848b9299a0a7aeb5bcc3cad1d8dfe6edf4fb020910171e252c333a41484f565d646b727980878e959ca3aab1b8bfc6cdd4dbe2e9f0f7fe050c131a21282f363d444b525960676e5aa5|030a11181f262d343b000050575e656c737a81888f969da40cb2b9c0c7ced5dce3eaf1f8ff060d141b222930373e454c535a61686f767d848b9299a0a7aeb5bcc3cad1d8dfe6edf4fb020910171e252c333a41484f565d646b727980878e959ca3aab1b8bfc6cdd4dbe2e9f0f7fe050c131a21282f363d444b525960676e5aa5|0|0|0|0|0|0",
];

const PALETTE: &[&str] = &[
    "1|1|255,0,128|1,2,3|39,40,41|1|ff0080",
    "1|1|255,0,128|1,2,3|60,61,62|1|ff0080",
    "1|1|255,0,128|1,2,3|81,82,83|1|ff0080",
    "1|1|255,0,128|1,2,3|0,0,0|0|ff0080",
    "1|1|255,0,128|1,2,3|0,0,0|0|ff0080",
    "1|1|255,0,128|1,2,3|0,0,0|0|ff0080",
    "1|1|255,0,128|1,2,3|0,0,0|0|ff0080",
    "1|1|255,0,128|1,2,3|0,0,0|0|ff0080",
    "1|1|255,0,128|1,2,3|0,0,0|0|ff0080",
    "1|1|255,0,128|1,2,3|0,0,0|0|ff0080",
    "1|1|255,0,128|1,2,3|0,0,0|0|ff0080",
    "1|1|255,0,128|1,2,3|0,0,0|0|ff0080",
    "1|1|255,0,128|1,2,3|0,0,0|0|ff0080",
    "1|1|255,0,128|1,2,3|0,0,0|0|ff0080",
    "1|1|255,0,128|1,2,3|0,0,0|0|ff0080",
    "1|1|255,0,128|1,2,3|0,0,0|0|ff0080",
];

const KEYCOLOR: &[(usize, &str)] = &[
    (
        378,
        "126|11100|1,2,3;255,0,9;7,8,9;0,0,0;0,0,0|0101020304ff0607|39303",
    ),
    (
        384,
        "126|11100|1,2,3;255,0,9;7,8,9;0,0,0;0,0,0|0101020304ff0607|40050",
    ),
    (
        300,
        "100|11000|1,2,3;255,0,9;0,0,0;0,0,0;0,0,0|0101020304ff0607|33241",
    ),
    (
        379,
        "126|11100|1,2,3;255,0,9;7,8,9;0,0,0;0,0,0|0101020304ff0607|39425",
    ),
];

const BATTERY: &[(&str, &str)] = &[
    ("50", "50"),
    ("100", "100"),
    ("101", "null"),
    ("", "null"),
    ("255,1", "null"),
    ("0", "0"),
];

const SAVE: &str = "130a010004070000000000000000000000000029";

#[test]
fn packets_match_the_javascript() {
    for (c, t, i, s, d, expected) in PACKETS {
        let p = build_packet(*c, *t, *i, *s, &unhex(d));
        assert_eq!(hex(&p), *expected, "packet {c:#x}");
        assert!(sum_ok(&p));
    }
}

#[test]
fn save_packet() {
    assert_eq!(hex(&build_save()), SAVE);
}

#[test]
fn inputs_are_normalised_the_same() {
    for (input, expected) in NORMALIZE {
        let got = normalize_input(&unhex(input)).map_or("null".to_owned(), |p| hex(&p));
        assert_eq!(got, *expected, "input {input}");
    }
}

#[test]
fn fragments_are_read_the_same() {
    for (input, expected) in FRAGMENTS {
        let raw = normalize_input(&unhex(input)).unwrap();
        let f = parse_fragment(&raw);
        let got = format!(
            "{}|{}|{}|{}|{}|{}|{}",
            f.cmd,
            u8::from(f.error),
            f.total,
            f.idx,
            f.sub,
            f.len,
            hex(&f.data)
        );
        assert_eq!(got, *expected, "fragment {input}");
    }
}

#[test]
fn chunks_are_split_the_same() {
    for (n, expected) in CHUNKS {
        let data = seq(*n, 1, 0);
        let lens: Vec<String> = split_chunks(&data)
            .iter()
            .map(|c| c.len().to_string())
            .collect();
        assert_eq!(lens.join(","), *expected, "length {n}");
    }
}

#[test]
fn parts_are_joined_the_same() {
    for (total, parts, expected) in JOIN {
        let mut map: HashMap<usize, Vec<u8>> = HashMap::new();
        for part in parts.split(',').filter(|p| !p.is_empty()) {
            let (k, h) = part.split_once(':').unwrap();
            map.insert(k.parse().unwrap(), unhex(h));
        }
        let got = format!(
            "{}|{}",
            u8::from(has_all_parts(&map, *total)),
            hex(&join_parts(&map, *total))
        );
        assert_eq!(got, *expected, "parts {parts}");
    }
}

#[test]
fn feature_reports_are_built_the_same() {
    for (c, size, n, k, o, sub, expected) in FEATURE_BUILD {
        let got = match build_feature(*c, *size, &seq(*n, *k, *o), *sub) {
            Ok(p) => {
                assert_eq!(p.len(), 520);
                trimmed(&p)
            }
            Err(_) => "ERR".to_owned(),
        };
        assert_eq!(got, *expected, "feature {c:#x} size {size}");
    }
}

#[test]
fn feature_reports_are_read_the_same() {
    let f1 = build_feature(0x84, 0x80, &seq(128, 5, 3), 0).unwrap();
    let f2 = build_feature(0x86, 0x17a, &seq(378, 7, 1), 0).unwrap();
    let cases: Vec<(Vec<u8>, u8)> = vec![
        (f1.to_vec(), 0x84),
        (f1[1..].to_vec(), 0x84),
        (f2.to_vec(), 0x86),
        (f2.to_vec(), 0x84),
        (f1[..6].to_vec(), 0x84),
        (vec![0x84, 0, 0, 0, 1, 0, 0, 9, 9, 9], 0x84),
        (vec![0x84, 0, 0, 0, 1, 0x10, 0, 9, 9, 9], 0x84),
    ];
    assert_eq!(cases.len(), FEATURE_PARSE.len());
    for ((raw, c), expected) in cases.iter().zip(FEATURE_PARSE) {
        let got = parse_feature(raw, *c).map_or("null".to_owned(), |f| {
            let head = format!("{}|{}|{}", f.cmd, f.size, hex(&f.data));
            let sum: u32 = f.data.iter().map(|b| u32::from(*b)).sum();
            format!("{}#{}#{}", &head[..head.len().min(60)], f.data.len(), sum)
        });
        assert_eq!(got, *expected);
    }
}

fn led_pattern() -> Vec<u8> {
    let mut v = seq(128, 7, 3);
    v[0x7e] = 0x5a;
    v[0x7f] = 0xa5;
    v
}

#[test]
fn led_blocks_are_edited_the_same() {
    let effects: Vec<Effect> = EFFECTS.iter().copied().chain([EFFECT_OFF]).collect();
    assert_eq!(effects.len(), LED.len());
    for (e, expected) in effects.iter().zip(LED) {
        let fx = Some(e);
        let mut led = led_pattern();
        assert!(is_valid_led(&led));
        set_mode(&mut led, e.mode);
        set_brightness(&mut led, fx, 7.4);
        set_speed(&mut led, fx, 3.0);
        set_color_index(&mut led, fx, 5.6);
        settle_color(&mut led, fx);
        set_sleep_value(&mut led, 11.5);
        let a = prepare_led_for_write(&led, fx, true, true);
        let b = prepare_led_for_write(&led, fx, false, false);
        let got = format!(
            "{}|{}|{}|{}|{}|{}|{}|{}|{}",
            hex(&led),
            hex(&a),
            hex(&b),
            get_brightness(&led, fx),
            get_speed(&led, fx),
            get_color_index(&led, fx),
            effective_color_index(&led, fx),
            u8::from(edits_colour(&led, &a)),
            u8::from(same_led(&led, &a)),
        );
        assert_eq!(got, *expected, "effect {}", e.name);
    }
}

#[test]
fn palettes_are_edited_the_same() {
    assert_eq!(EFFECTS.len(), PALETTE.len());
    for (e, expected) in EFFECTS.iter().zip(PALETTE) {
        let mut rgb = seq(512, 3, 1);
        let r1 = set_palette_color(&mut rgb, e, 0, [300, -5, 128]);
        let r2 = set_palette_color(&mut rgb, e, 6, [1, 2, 3]);
        let mut small = seq(100, 1, 0);
        let g0 = join(get_palette_color(&rgb, e, 0));
        let g6 = join(get_palette_color(&rgb, e, 6));
        let gs = join(get_palette_color(&small, e, 6));
        let rs = set_palette_color(&mut small, e, 6, [1, 1, 1]);
        let o = pal_offset(e.slot, 0);
        let got = format!(
            "{}|{}|{}|{}|{}|{}|{}",
            u8::from(r1),
            u8::from(r2),
            g0,
            g6,
            gs,
            u8::from(rs),
            hex(&rgb[o..o + 3])
        );
        assert_eq!(got, *expected, "effect {}", e.name);
    }
}

#[test]
fn key_colours_are_edited_the_same() {
    for (n, expected) in KEYCOLOR {
        let mut c = seq(*n, 1, 0);
        let lc = led_count(c.len());
        let results = [
            set_key_color(&mut c, 0, [1, 2, 3]),
            set_key_color(&mut c, 5, [300, -1, 9]),
            set_key_color(&mut c, 125, [7, 8, 9]),
            set_key_color(&mut c, -1, [1, 1, 1]),
            set_key_color(&mut c, lc as i64, [1, 1, 1]),
        ];
        let r: String = results.iter().map(|x| if *x { '1' } else { '0' }).collect();
        let gets: Vec<String> = [0i64, 5, 125, 126, -1]
            .iter()
            .map(|i| join(get_key_color(&c, *i)))
            .collect();
        let sum: u32 = c.iter().map(|b| u32::from(*b)).sum();
        let got = format!(
            "{}|{}|{}|{}|{}",
            led_count(c.len()),
            r,
            gets.join(";"),
            hex(&c[..8]),
            sum
        );
        assert_eq!(got, *expected, "length {n}");
    }
}

#[test]
fn battery_is_read_the_same() {
    for (input, expected) in BATTERY {
        let data: Vec<u8> = input
            .split(',')
            .filter(|s| !s.is_empty())
            .map(|s| s.parse().unwrap())
            .collect();
        let got = parse_battery(&data).map_or("null".to_owned(), |v| v.to_string());
        assert_eq!(got, *expected, "input {input}");
    }
}

#[test]
fn effect_table_matches() {
    assert_eq!(EFFECTS.len(), 16);
    assert_eq!(effect_of(0), Some(EFFECT_OFF));
    assert_eq!(effect_of(21).map(|e| e.slot), Some(18));
    assert_eq!(effect_of(9), None);
}
