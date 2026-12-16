// workbench: native
use std::{fs::File, io::Read};

fn main() -> Result<(), Box<dyn std::error::Error>> {
    // %% Open a file and capture a vector
    let mut letters = File::open("letters.txt")?;
    let weights = vec![10_i32, 4];
    let predict = move |x: i32| weights[0] + x;
    // %% Read the next two bytes
    let mut buffer = [0u8; 2];
    letters.read_exact(&mut buffer)?;
    println!("{}:{}", std::str::from_utf8(&buffer)?, predict(3));
    Ok(())
}
