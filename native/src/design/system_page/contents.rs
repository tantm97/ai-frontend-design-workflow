//! The list of contents: chapters, and the components by group. It stays in view beside the page
//! and is a menu at the top of a narrow window.

use crate::design::compose::ComponentDef;
use crate::design::html::escape_html as esc;

/// One chapter of the foundations: the id it is linked by, and its title.
pub(super) type Chapter<'a> = (&'a str, &'a str);

/// The id of a component group.
pub(super) fn group_id(index: usize) -> String {
    format!("group-{}", index + 1)
}

/// The navigation. `data-dfw-tool` leaves it working in the Studio, where a click selects.
pub(super) fn contents(
    product: &str,
    chapters: &[Chapter],
    groups: &[(&str, Vec<&ComponentDef>)],
) -> String {
    let link = |id: &str, title: &str| {
        format!("<li data-dfw-own=\"hidden\"><a href=\"#{id}\" data-dfw-own=\"aria-current\">{}</a></li>", esc(title))
    };
    let foundations: String = chapters.iter().map(|(id, title)| link(id, title)).collect();
    let mut components = String::new();
    for (i, (group, list)) in groups.iter().enumerate() {
        let items: String = list
            .iter()
            .map(|d| link(&format!("c-{}", esc(d.display_name())), d.display_name()))
            .collect();
        components.push_str(&format!(
            "<div data-dfw-own=\"hidden\"><a class=\"ds-nav__group\" href=\"#{}\" data-dfw-own=\"aria-current\">{}</a><ul>{items}</ul></div>",
            group_id(i),
            esc(group)
        ));
    }
    format!(
        "<nav class=\"ds-nav\" id=\"contents\" aria-label=\"Contents\" data-dfw-tool data-dfw-own=\"style\">
  <details data-dfw-own=\"open\"><summary><b>Contents</b> <span data-ds-here></span></summary>
  <div class=\"ds-nav__body\" data-dfw-own=\"style\">
  <p class=\"ds-nav__title\">{}</p>
  <label class=\"ds-find\"><span>Find by name</span><input type=\"search\" autocomplete=\"off\" spellcheck=\"false\"></label>
  <p class=\"ds-nav__none\" data-dfw-own=\"hidden\" hidden>Nothing has this name.</p>
  <div data-dfw-own=\"hidden\"><a class=\"ds-nav__group\" href=\"#foundations\" data-dfw-own=\"aria-current\">Foundations</a><ul>{foundations}</ul></div>
  {components}
  </div></details>
</nav>",
        esc(if product.is_empty() { "Design System" } else { product })
    )
}
