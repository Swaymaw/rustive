use threshold_profile::cutoff;

fn main() {
    // %% Load measurements
    let measurements: Vec<u32> = std::fs::read_to_string("measurements.txt")
        .expect("read the measurements file")
        .split_whitespace()
        .map(|s| s.parse().expect("whole number"))
        .collect();

    // %% Threshold
    let threshold = cutoff();

    // %% Report
    let count = measurements.iter().filter(|&&n| n >= threshold).count();
    println!("## Threshold report\n\n**{count}** values meet the cutoff of `{threshold}`.");
}
