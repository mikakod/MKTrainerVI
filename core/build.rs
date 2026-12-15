
use std::collections::BTreeMap;
use std::fmt::Write as _;
use std::path::PathBuf;

fn main() {
    println!("cargo::rustc-check-cfg=cfg(vehicle_cache)");
    println!("cargo:rerun-if-env-changed=MK_VEHICLE_CACHE");
    if let Some(path) = std::env::var_os("MK_VEHICLE_CACHE") {
        let path = PathBuf::from(path);
        println!("cargo:rerun-if-changed={}", path.display());
        if path.is_file() {
            println!("cargo:rustc-cfg=vehicle_cache");
        }
    }
    println!("cargo:rerun-if-env-changed=MK_TRANSLATIONS");
    let dir = std::env::var_os("MK_TRANSLATIONS")
        .map(PathBuf::from)
        .unwrap_or_else(|| PathBuf::from(std::env::var_os("CARGO_MANIFEST_DIR").unwrap()).join("../translations"));
    println!("cargo:rerun-if-changed={}", dir.display());

    let mut files: Vec<PathBuf> = match std::fs::read_dir(&dir) {
        Ok(rd) => rd.filter_map(|e| Some(e.ok()?.path())).filter(|p| p.extension().is_some_and(|x| x == "toml")).collect(),
        Err(e) => {
            println!("cargo:warning=no translations ({}: {e}): English only", dir.display());
            Vec::new()
        }
    };
    files.sort();

    let mut out = String::from("pub static LANGS: &[Lang] = &[\n");
    for path in &files {
        println!("cargo:rerun-if-changed={}", path.display());
        let code = path.file_stem().unwrap().to_string_lossy().into_owned();
        if code.eq_ignore_ascii_case("en") {
            continue;
        }
        let fail = |why: String| -> ! { panic!("translations/{code}.toml: {why}") };
        if !code.chars().all(|c| c.is_ascii_alphanumeric() || c == '-' || c == '_') {
            fail("the file name must be a language code such as de or zh-CN".into());
        }
        let text = std::fs::read_to_string(path).unwrap_or_else(|e| fail(e.to_string()));
        let doc: toml::Table = text.parse().unwrap_or_else(|e: toml::de::Error| fail(e.to_string()));
        let field = |k: &str| doc.get(k).and_then(|v| v.as_str()).unwrap_or("").trim().to_string();
        let name = field("language");
        if name.is_empty() {
            fail("needs language = \"<the language's own name>\"".into());
        }
        let Some(table) = doc.get("strings").and_then(|v| v.as_table()) else { fail("needs a [strings] table".into()) };
        let mut strings = BTreeMap::new();
        for (k, v) in table {
            let Some(v) = v.as_str() else { fail(format!("{k:?}: the translation must be text in quotes")) };
            if !v.trim().is_empty() {
                strings.insert(k.as_str(), v);
            }
        }
        let rtl = doc.get("rtl").and_then(|v| v.as_bool()).unwrap_or(false);
        writeln!(out, "    Lang {{ code: {code:?}, name: {name:?}, font: {:?}, rtl: {rtl}, strings: &[", field("font")).unwrap();
        for (k, v) in strings {
            writeln!(out, "        ({k:?}, {v:?}),").unwrap();
        }
        out.push_str("    ] },\n");
    }
    out.push_str("];\n");
    let dest = PathBuf::from(std::env::var_os("OUT_DIR").unwrap()).join("lang_data.rs");
    std::fs::write(dest, out).unwrap();
    build_logo();
    build_world_models();
}

fn build_world_models() {
    let path = "../resources/shipped/world-models.tsv";
    println!("cargo:rerun-if-changed={path}");
    let source = std::fs::read_to_string(path).unwrap();
    let mut models = Vec::new();
    let mut previous = None;
    for line in source.lines() {
        let (key, name) = line.split_once('\t').expect("expected world model ID and name");
        let id = u64::from_str_radix(key, 16).expect("invalid world model ID");
        assert!(previous.is_none_or(|last| last < id), "duplicate or unsorted world model ID {key}");
        assert!(!name.is_empty() && !name.contains(['\0', '\t']), "invalid world model name for {key}");
        previous = Some(id);
        models.push((name, id));
    }
    // Keep similar names together for DEFLATE. The parallel ID array is nearly random.
    models.sort_unstable();
    let mut ids = Vec::with_capacity(models.len() * 8);
    let mut names = Vec::new();
    for (name, id) in models {
        ids.extend_from_slice(&id.to_le_bytes());
        names.extend_from_slice(name.as_bytes());
        names.push(0);
    }
    let out = PathBuf::from(std::env::var_os("OUT_DIR").unwrap());
    std::fs::write(out.join("world.ids"), ids).unwrap();
    std::fs::write(out.join("world.names.z"), miniz_oxide::deflate::compress_to_vec_zlib(&names, 9)).unwrap();
}

fn build_logo() {
    let out_dir = PathBuf::from(std::env::var_os("OUT_DIR").unwrap());
    let core = PathBuf::from(std::env::var_os("CARGO_MANIFEST_DIR").unwrap());
    let path = core.join("../resources/MenuLogo280x92.png");
    println!("cargo:rerun-if-changed={}", path.display());

    let write_empty = |why: &str| {
        println!("cargo:warning=MenuLogo280x92.png {why}; using text header");
        std::fs::write(out_dir.join("logo.bgra"), []).unwrap();
        std::fs::write(
            out_dir.join("logo_meta.rs"),
            "pub const LOGO_W: usize = 0;\npub const LOGO_H: usize = 0;\npub const LOGO_OPAQUE_RIGHT: bool = false;\npub static LOGO_BGRA: &[u8] = &[];\n",
        )
        .unwrap();
    };

    let Ok(file) = std::fs::File::open(&path) else {
        return write_empty("not found");
    };
    let mut decoder = png::Decoder::new(std::io::BufReader::new(file));
    decoder.set_transformations(png::Transformations::EXPAND | png::Transformations::STRIP_16);
    let Ok(mut reader) = decoder.read_info() else {
        return write_empty("could not be read");
    };
    let mut buf = vec![0u8; reader.output_buffer_size()];
    let Ok(info) = reader.next_frame(&mut buf) else {
        return write_empty("failed to decode");
    };
    let (w, h) = (info.width as usize, info.height as usize);
    let src = &buf[..info.buffer_size()];
    let mut bgra = Vec::with_capacity(w * h * 4);
    match info.color_type {
        png::ColorType::Rgba => {
            for p in src.chunks_exact(4) {
                bgra.extend([p[2], p[1], p[0], p[3]]);
            }
        }
        png::ColorType::Rgb => {
            for p in src.chunks_exact(3) {
                bgra.extend([p[2], p[1], p[0], 255]);
            }
        }
        png::ColorType::GrayscaleAlpha => {
            for p in src.chunks_exact(2) {
                bgra.extend([p[0], p[0], p[0], p[1]]);
            }
        }
        png::ColorType::Grayscale => {
            for &g in src {
                bgra.extend([g, g, g, 255]);
            }
        }
        _ => return write_empty("has unsupported color type"),
    }
    let right_sum: usize = (0..h).map(|y| bgra[(y * w + w.saturating_sub(1)) * 4 + 3] as usize).sum();
    let opaque_right = h > 0 && right_sum / h > 240;
    std::fs::write(out_dir.join("logo.bgra"), &bgra).unwrap();
    std::fs::write(
        out_dir.join("logo_meta.rs"),
        format!(
            "pub const LOGO_W: usize = {w};\npub const LOGO_H: usize = {h};\npub const LOGO_OPAQUE_RIGHT: bool = {opaque_right};\npub static LOGO_BGRA: &[u8] = include_bytes!(concat!(env!(\"OUT_DIR\"), \"/logo.bgra\"));\n"
        ),
    )
    .unwrap();
}
