use revia_core::digest::sha256_hex;
use revia_core::minimal_std::{execute_minimal_std, NativeStdRequest, StdOperation, StdValue};
use std::io::{self, Read};

fn main() {
    let mut input = String::new();
    io::stdin().read_to_string(&mut input).unwrap();
    let digest = format!("sha256:{}", sha256_hex(input.as_bytes()));
    let request = NativeStdRequest::new(
        std::env::args().nth(1).expect("fixture graph revision"),
        StdOperation::TextScalarCount,
        [("value".to_owned(), StdValue::Text(input))].into(),
        digest,
    );
    let StdValue::Int(count) = execute_minimal_std(&request).unwrap() else {
        panic!("unexpected result type");
    };
    println!("{count}");
}
