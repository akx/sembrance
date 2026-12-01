=====================
 Writing the manual
=====================

.. _manual:

The manual is written in reStructuredText, which is the markup language that
Sphinx uses. This page explains the conventions we follow, and why we follow
them; read it before you send a patch.

Paragraphs
==========

Write one sentence per line. When a sentence is too long to fit, break it at a
clause boundary, for example after a comma that comes before a conjunction, or
before a subordinate clause, because that keeps diffs small.

- Short items stay on one line.
- A long item, such as this one, which goes on for quite a while, is wrapped at its
  clauses and keeps its hanging indentation.

  A second paragraph in the same item. It is indented like the first.

#. Numbered items work the same way. So do items that start with a number,
   like this one.

:param path: The path to the file. It must exist, or the function raises
   :exc:`FileNotFoundError`.
:returns: The number of lines.

Term
   A definition, which is indented under its term. It can be rewrapped too.

.. note:: Notes are prose. Their first line starts right after the directive,
   and the rest is indented.

   A second paragraph in the note.

.. versionchanged:: 2.0
   The *path* parameter accepts any path-like object. Strings still work.

.. function:: count_lines(path, *, encoding="utf-8")

   Count the lines in *path*. Blank lines are counted too; use
   :func:`count_words` if you need words instead.

Code and other literal text
===========================

A paragraph that ends with two colons introduces a literal block, which is
never touched::

    for line in open(path):  # This comment. Has two sentences.
        total += 1

.. code-block:: python

   print("Code blocks. Are left alone.")

.. toctree::
   :maxdepth: 2

   intro
   usage

+------------------------+------------+
| Tables. Are untouched. | Cell. Two. |
+------------------------+------------+

>>> print("Doctests. Too.")
Doctests. Too.

| Line blocks keep. Their lines.
| Exactly as written.

.. A comment. It is not rendered, so it is left as it is.

.. sembrance-ignore

This paragraph is ignored. It stays exactly as it was written, even though it
has two sentences.

.. [#] A footnote. Footnotes are prose, so they are formatted too.
