use cubify_formats::{bmd, rarc, yaz0};
fn report(name: &str, d: &[u8]) {
    match bmd::read(d, name) {
        Ok(m) => {
            let tris: usize = m.shapes.iter().map(|s| s.tris.len()).sum();
            let tex = m.decode_textures(d);
            let bad: Vec<_> = tex.iter().filter_map(|t| t.as_ref().err().map(|e| e.to_string())).collect();
            let geo = m.build_geometry();
            let (mut lo, mut hi) = ([f32::MAX; 3], [f32::MIN; 3]);
            for g in &geo { for r in 0..3 { lo[r] = lo[r].min(g.min[r]); hi[r] = hi[r].max(g.max[r]); } }
            println!("{name}: joints {} evp {} drw {} shapes {} tris {} mats {} tex {} (bad {}) INF1 {:?} ind {} bbox {:?}..{:?}",
                m.joints.len(), m.envelopes.len(), m.draw_matrices.len(), m.shapes.len(), tris, m.materials.len(), m.textures.len(), bad.len(), m.inf1_counts, m.indirect_table_on,
                lo.map(|x| x.round()), hi.map(|x| x.round()));
            for b in bad { println!("   texture error: {b}"); }
        }
        Err(e) => println!("{name}: ERROR {e}"),
    }
}
fn main() {
    for p in std::env::args().skip(1) {
        let raw = std::fs::read(&p).unwrap();
        let d = yaz0::decompress_if_needed(&raw).unwrap();
        if rarc::is_rarc(&d) {
            let a = rarc::read(&d).unwrap();
            for f in &a.files { if f.path.ends_with(".bmd") || f.path.ends_with(".bdl") { report(&format!("{p}:{}", f.path), &f.data); } }
        } else { report(&p, &d); }
    }
}
