//! Print a request file as hex: `dump_request <prompt ids,comma> <reply ids,comma> <end token>`.
//! Used by tests/request_matches_spool.py to compare with FlashProve's spool.whole_reply.

fn ids(s: &str) -> Vec<u32> {
    s.split(',').filter(|x| !x.is_empty()).map(|x| x.parse().expect("token id")).collect()
}

fn main() {
    let a: Vec<String> = std::env::args().collect();
    let prompt = ids(&a[1]);
    let reply = ids(&a[2]);
    let end: u32 = a[3].parse().unwrap();
    match fp_core::request_bytes(&prompt, &reply, &[end]) {
        Ok(b) => println!("{}", b.iter().map(|x| format!("{x:02x}")).collect::<String>()),
        Err(e) => println!("ERR {e:?}"),
    }
}
