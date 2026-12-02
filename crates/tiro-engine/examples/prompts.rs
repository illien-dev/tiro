//! Prints the improver's system prompts as JSON, for scripts that ask a server directly.

use tiro_engine::improve::{Lang, Tier};
use tiro_engine::polish;

fn main() {
    let es = |tier, format| polish::system_prompt(tier, &[], false, format, Lang::Es);
    let prompts = serde_json::json!({
        "short": es(Tier::Short, true),
        "medium": es(Tier::Medium, true),
        "long": es(Tier::Long, true),
        "plain": es(Tier::Medium, false),
        "plain_long": es(Tier::Long, false),
        "short_en": polish::system_prompt(Tier::Short, &[], false, true, Lang::En),
        "edit": polish::EDIT,
    });
    println!("{prompts}");
}
