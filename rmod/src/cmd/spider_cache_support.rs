//! Port of src/spiderCacheSupport.in.lua.

/// One scDescriptT entry: cache dir and its timestamp file.
struct ScDescript {
    dir: String,
    timestamp: Option<String>,
}

pub fn main(_args: Vec<String>) -> i32 {
    todo!("spiderCacheSupport.in.lua:main")
}

/// buildFromEnvVars(cacheDirs, updateFn)
fn build_from_env_vars(_cache_dirs: &str, _update_fn: Option<&str>) -> Vec<ScDescript> {
    todo!("spiderCacheSupport.in.lua:buildFromEnvVars")
}

/// buildFromDescript(descriptFn): None if the file cannot be read.
fn build_from_descript(_descript_fn: &str) -> Option<Vec<ScDescript>> {
    todo!("spiderCacheSupport.in.lua:buildFromDescript")
}
