pub fn list_all_outputs() -> Vec<(String, i32, i32, u32, u32)> {
    crate::libraries::process::list_sway_outputs(None)
        .into_iter()
        .filter(|o| o.width > 0 && o.height > 0)
        .map(|o| (o.name, o.x, o.y, o.width, o.height))
        .collect()
}
