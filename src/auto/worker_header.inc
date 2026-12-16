
// Generated worker transport. The original source uses none of these items.
type __RnbV3Error = Box<dyn std::error::Error>;
fn __rnb_v3_read<T, F>(root: &std::path::Path, i: usize, _: &F) -> Result<T, __RnbV3Error>
where T: ::serde::de::DeserializeOwned,
      F: Fn(&std::path::Path) -> Result<T, __RnbV3Error>
{
    let input = std::io::BufReader::new(std::fs::File::open(root.join(format!("{i}.json")))?);
    Ok(::serde_json::from_reader(input)?)
}

fn __rnb_v3_save<T, F>(root: &std::path::Path, i: usize, cell: &F) -> Result<(), __RnbV3Error>
where T: ::serde::Serialize + ::serde::de::DeserializeOwned,
      F: Fn(&std::path::Path) -> Result<T, __RnbV3Error>
{
    let result = cell(root)?;
    let bytes = ::serde_json::to_vec(&result)?;
    if bytes.len() > 64 * 1024 * 1024 {
        return Err("cell produced more than 64 MiB of JSON".into());
    }
    let _: T = ::serde_json::from_slice(&bytes)?;
    std::fs::write(root.join(format!("{i}.new")), bytes)?;
    std::fs::rename(root.join(format!("{i}.new")), root.join(format!("{i}.json")))?;
    Ok(())
}

#[allow(unused, unreachable_code, redundant_semicolons)]
fn main() -> Result<(), __RnbV3Error> {
    let mut __rnb_v3_args = std::env::args_os().skip(1);
    let __rnb_v3_root = std::path::PathBuf::from(__rnb_v3_args.next().ok_or("cache path missing")?);
    let __rnb_v3_index: usize = __rnb_v3_args.next().ok_or("cell missing")?.to_str().ok_or("invalid cell")?.parse()?;
