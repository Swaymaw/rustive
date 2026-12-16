fn bonus() -> usize {
    2
}

fn main() {
    // %% borrow
    let v = vec![1, 2];
    let b = &v;
    println!("value={}", b.len() + bonus());

    // %% move and shadow
    let owned = v;
    let v = owned.len();
    eprintln!("n={v}");

    // %% later
    println!("later");
}
