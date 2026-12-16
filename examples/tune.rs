fn cell_load() -> Vec<u32> {
    println!("Loading dataset");
    std::fs::read_to_string("measurements.txt")
        .expect("read measurements.txt")
        .split_whitespace()
        .map(|value| value.parse().expect("a whole number"))
        .collect()
}

fn cell_threshold() -> u32 {
    20
}

fn cell_count(load: Vec<u32>, threshold: u32) -> usize {
    load.into_iter().filter(|&value| value >= threshold).count()
}

fn cell_report(count: usize) -> String {
    format!("{count} measurements meet the threshold")
}

fn main() {
    let report = cell_report(cell_count(cell_load(), cell_threshold()));
    println!("{report}");
}
