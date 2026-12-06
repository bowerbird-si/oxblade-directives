//! Quick start: the README shows this program, and CI builds and runs it.

use oxblade::{engine::Environment, loader::MemoryLoader};

fn main() -> oxblade::error::Result<()> {
    let mut loader = MemoryLoader::new();
    loader.insert(
        "welcome",
        "@istrue(member) Welcome back, {{ name }}! @endistrue\n\
         @isnull(company) No company yet. @endisnull\n\
         @repeat(count)• @endrepeat\n\
         @fa('user', 'large')\n\
         @dataAttributes({controller: 'greeting', action: 'hello'})\n",
    );
    let blade = oxblade_directives::register(Environment::builder(loader))?.build();
    let data = serde_json::json!({ "member": true, "name": "Ada", "company": null, "count": 3 });
    print!("{}", blade.render_json("welcome", &data)?);
    Ok(())
}
