"""Exact condition-evaluator boundaries; preserve the complete server response."""

import sys


class Marker:
    pass


if 1 < 2 < 3:
    chained_yes = Marker
else:
    chained_no = Marker

if None is None:
    identity_yes = Marker
else:
    identity_no = Marker

if True is not False:
    negative_identity_yes = Marker
else:
    negative_identity_no = Marker

if "in" in "linux":
    string_membership_yes = Marker
else:
    string_membership_no = Marker

if sys.version_info[-1] == 0:
    negative_index_yes = Marker
else:
    negative_index_no = Marker

if (3, 15).major == 3:
    tuple_attribute_yes = Marker
else:
    tuple_attribute_no = Marker

if sys.version_info[-99] == 0:
    distant_index_yes = Marker
else:
    distant_index_no = Marker

if sys.version_info[0:2:1] == (3, 15):
    unit_step_yes = Marker
else:
    unit_step_no = Marker

if sys.version_info[0:2:2] == (3,):
    wide_step_yes = Marker
else:
    wide_step_no = Marker

