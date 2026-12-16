// workbench: native
use candle_core::{Device, Tensor};

fn main() -> candle_core::Result<()> {
    // %% Produce
    let device = Device::Cpu;
    let a = Tensor::arange(0f32, 6f32, &device)?.reshape((2, 3))?;
    let b = Tensor::arange(0f32, 12f32, &device)?.reshape((3, 4))?;
    let c = a.matmul(&b)?;
    // %% Consume
    println!("{}", c.get(0)?.get(0)?.to_scalar::<f32>()?);
    Ok(())
}
