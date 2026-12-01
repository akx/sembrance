#!/usr/bin/env python3
# -*- coding: utf-8 -*-
"""A sample module. It exists to test the formatter.

The formatter should split these sentences and keep the structure of the
docstring sections intact, including Google, NumPy and reST styles.
"""

import os  # noqa: F401. A trailing comment.


def frobnicate(path, mode=0):
    """Frobnicate the file at the given path. Return the result.

    Args:
        path (str): The path of the file. It must exist, and it must be readable by
            the current user.
        mode (int): The mode. Defaults to zero.

    Returns:
        The frobnicated value. Or None if nothing happened.

    Example::

        frobnicate("a.txt"). strip()

    >>> frobnicate("x"). upper()
    'X'
    """
    # Open the file. Read it all.
    with open(path) as f:  # type: ignore
        return f.read()


class Widget:
    """A widget. One line only."""

    def size(self):
        """Compute the size.

        Parameters
        ----------
        scale : float
            The scale factor. Must be positive.

        :raises ValueError: If the scale is negative. Always.
        """
        return 1
