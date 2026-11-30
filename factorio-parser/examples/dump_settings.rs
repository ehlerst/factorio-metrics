fn main() {
    // load level.dat0
    let zip_path = "../fixtures/factorio-save.zip";
    let file = std::fs::File::open(zip_path).unwrap();
    let mut za = zip::ZipArchive::new(file).unwrap();
    let name = za.file_names().find(|n| n.ends_with("/level.dat0")).unwrap().to_string();
    let mut raw = Vec::new();
    std::io::Read::read_to_end(&mut za.by_name(&name).unwrap(), &mut raw).unwrap();
    let mut d0 = Vec::new();
    std::io::Read::read_to_end(&mut flate2::read::ZlibDecoder::new(raw.as_slice()), &mut d0).unwrap();
    println!("len {}", d0.len());

    let mut offset = 0usize;
    let mods = factorio_save_state::level_dat::parse_header_and_mods(&d0, &mut offset).unwrap();
    println!("mods: {:?}", mods);
    println!("after mods: {}", offset);
    let mut settings_offset = offset;
    let settings = factorio_save_state::level_dat::parse_startup_settings(&d0, &mut settings_offset).unwrap();
    println!("settings entries: {}", settings.entries.len());
    println!("offset_after: {}", settings.offset_after);
    for (i, e) in settings.entries.iter().enumerate() {
        println!("{:2}: {} = {:?}", i, e.key, e.value);
    }
}
