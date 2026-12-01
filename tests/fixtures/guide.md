---
title: A sample document. With front matter.
---

# Getting started. Quickly

Semantic line breaks are a technique for writing prose in plain text, in which you break lines at the end of each sentence, and also at the end of clauses where it makes sense. This makes diffs cleaner because a change to one clause doesn't ripple through the rest of the paragraph; it also makes it easier to see the structure of what you've written, e.g. when a sentence is too long.

This paragraph was hard-wrapped by an editor at a narrow width, so its line
breaks fall in arbitrary places. A semantic formatter should rejoin them, and
then break them again where a human would.

This paragraph is already in sembr,
with a clause on its own line,
and it should come back unchanged.

- A tight list item. With two sentences.
- [ ] A task item, which is long enough that it has to be split somewhere sensible to fit.
  1. A nested ordered item. Also split.

> A quote. Inside a quote, with a `code span. That has periods.` in it.
>
> > A nested quote, and a hard break  
> > right here. Then more text.

| Tables. Are. | Untouched. |
|--------------|------------|
| Yes. Really. | Ok.        |

```rust
// Code blocks. Are untouched.
fn main() {}
```

Text with a footnote[^1]. And a [reference link] that spans
words. Version v1.2.3 costs 3.14 dollars, i.e. not much. See Fig. 3 for details.

[^1]: The footnote. It has two sentences.

[reference link]: https://example.com/a.b

<!-- sembrance-ignore -->
This paragraph is ignored. On purpose.
