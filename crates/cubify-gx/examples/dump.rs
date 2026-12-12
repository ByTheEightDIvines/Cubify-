use cubify_formats::{bmd, rarc, yaz0};
fn main() {
    let mut args = std::env::args().skip(1);
    let out = std::path::PathBuf::from(args.next().unwrap());
    std::fs::create_dir_all(&out).unwrap();
    let mut n = 0;
    for p in args {
        let d = yaz0::decompress_if_needed(&std::fs::read(&p).unwrap()).unwrap();
        let mut models = vec![];
        if rarc::is_rarc(&d) { for f in rarc::read(&d).unwrap().files { if f.path.ends_with(".bmd") || f.path.ends_with(".bdl") { models.push((f.path.replace('/', "_"), f.data)); } } }
        else { models.push((std::path::Path::new(&p).file_name().unwrap().to_string_lossy().into_owned(), d)); }
        for (name, data) in models {
            let m = bmd::read(&data, &name).unwrap();
            for mat in &m.materials {
                let w = cubify_gx::shader::material_wgsl(mat, &m.texture_names);
                std::fs::write(out.join(format!("{name}__{:02}_{}.wgsl", mat.index, mat.name.replace('/', "_"))), w).unwrap();
                n += 1;
            }
        }
    }
    println!("{n} shaders");
}
