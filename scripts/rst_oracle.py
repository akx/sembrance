"""Check that formatting did not change how docutils parses reST files.

    uv run --with docutils python -I scripts/rst_oracle.py REPO_DIR

For every `.rst` file that differs from HEAD in the git checkout REPO_DIR,
both versions are parsed with docutils and their doctrees compared, with
whitespace collapsed and line numbers dropped. Sphinx's roles and
directives are unknown to docutils, so they are stubbed: roles become
literals, and directives keep their arguments, options and content; the
content of directives that hold prose (`note`, `function`, ...) is parsed as
reST, the rest is kept as a literal block.

Exits 1 if any file parses differently.
"""

import io
import re
import subprocess
import sys
from concurrent.futures import ProcessPoolExecutor

from docutils import nodes
from docutils.core import publish_doctree
from docutils.parsers.rst import Directive, directives, roles

# Mirrors PROSE_CONTENT in crates/sembrance-rst/src/scan.rs, which follows what
# Sphinx does with these directives.
PROSE = set(
    """
    attention caution danger error hint important note tip warning admonition
    topic sidebar epigraph highlights pull-quote compound container figure
    list-table seealso todo versionadded versionchanged versionremoved
    deprecated only glossary hlist centered function method class attribute
    data exception module decorator decoratormethod classmethod staticmethod
    abstractmethod coroutinefunction coroutinemethod property type macro
    member var struct union enum enumerator concept envvar option cmdoption
    describe object confval event directive role deprecated-removed
    impl-detail audit-event opcode pdbcommand 2to3fixer
    """.split()
)


class AnyOptions(dict):
    def __missing__(self, key):
        return directives.unchanged


class Stub(Directive):
    has_content = True
    optional_arguments = 1
    final_argument_whitespace = True
    option_spec = AnyOptions(stub=directives.unchanged)

    def run(self):
        node = nodes.container(classes=["stub-" + self.name])
        for arg in self.arguments:
            node += nodes.paragraph(text=" ".join(arg.split()))
        for key, value in sorted(self.options.items()):
            node += nodes.field_name(text=f"{key}={value}")
        if self.name.rsplit(":", 1)[-1].lower() in PROSE:
            self.state.nested_parse(self.content, self.content_offset, node)
        elif self.content:
            node += nodes.literal_block(text="\n".join(self.content))
        return [node]


class StubAdmonition(Stub):
    """Sphinx admonitions take no arguments: their first line is content."""

    optional_arguments = 0


# Sphinx's admonition-like directives (docutils knows the others).
ADMONITIONS = {"seealso", "todo"}


def stub_role(name, rawtext, text, lineno, inliner, options=None, content=None):
    return [nodes.literal(rawtext, " ".join(text.split()), classes=["role-" + name])], []


_directive = directives.directive
_role = roles.role


def directive(name, language_module, document):
    cls, messages = _directive(name, language_module, document)
    if cls:
        return cls, messages
    return (StubAdmonition if name.lower() in ADMONITIONS else Stub), []


def role(name, language_module, lineno, reporter):
    fn, messages = _role(name, language_module, lineno, reporter)
    return (fn, messages) if fn else (stub_role, [])


directives.directive = directive
roles.role = role


def dump(src):
    tree = publish_doctree(
        src,
        settings_overrides={
            "report_level": 1,
            "halt_level": 5,
            "warning_stream": io.StringIO(),
            "file_insertion_enabled": False,
            "raw_enabled": False,
        },
    )
    text = re.sub(r' (line|source)="[^"]*"', "", tree.pformat())
    return " ".join(text.split())


def check(args):
    repo, path = args
    before = subprocess.run(
        ["git", "-C", repo, "show", "HEAD:" + path], capture_output=True, text=True, check=True
    ).stdout
    with open(f"{repo}/{path}", encoding="utf-8") as f:
        after = f.read()
    a, b = dump(before), dump(after)
    if a == b:
        return None
    at = next((i for i, (x, y) in enumerate(zip(a, b)) if x != y), min(len(a), len(b)))
    return f"{path}\n  before: …{a[max(0, at - 120):at + 120]}\n  after:  …{b[max(0, at - 120):at + 120]}"


def main():
    repo = sys.argv[1]
    files = subprocess.run(
        ["git", "-C", repo, "diff", "--name-only", "--", "*.rst"],
        capture_output=True,
        text=True,
        check=True,
    ).stdout.split()
    with ProcessPoolExecutor() as pool:
        bad = [r for r in pool.map(check, [(repo, f) for f in files], chunksize=4) if r]
    for r in bad:
        print(r)
    print(f"   {len(files)} .rst files changed, {len(bad)} parse differently")
    sys.exit(1 if bad else 0)


if __name__ == "__main__":
    main()
