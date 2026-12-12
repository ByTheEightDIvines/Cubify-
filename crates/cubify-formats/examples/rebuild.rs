use cubify_formats::{bmd, bmdedit, yaz0};
fn main() {
    let a: Vec<String> = std::env::args().collect();
    for p in &a[2..] {
        let d = yaz0::decompress_if_needed(&std::fs::read(p).unwrap()).unwrap();
        let b = bmd::read(&d, p).unwrap();
        let e = bmdedit::EditModel::from_bmd(&b).unwrap();
        let out = bmdedit::write(&d, &b, &e).unwrap();
        let n = format!("{}/{}", a[1], std::path::Path::new(p).file_name().unwrap().to_string_lossy());
        std::fs::write(&n, &out).unwrap();
        let b2 = bmd::read(&out, &n).unwrap();
        let rig = |b: &bmd::Bmd| b.draw_matrices.iter().filter(|d| matches!(d, bmd::DrawMatrix::Rigid(_))).count();
        println!("{:<22} {:>8} -> {:>8} bytes | drw {} ({} rigid + 2x{} evp) -> {} ({} + 2x{}) | INF1 {:?} -> {:?}", std::path::Path::new(p).file_name().unwrap().to_string_lossy(), d.len(), out.len(), b.draw_matrices.len(), rig(&b), b.envelopes.len(), b2.draw_matrices.len(), rig(&b2), b2.envelopes.len(), b.inf1_counts, b2.inf1_counts);
    }
}
