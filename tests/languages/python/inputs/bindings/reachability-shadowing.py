"""Condition evaluation under shadows, aliases, strings, and mixed comparisons."""

import os
import platform
import sys
import sys as runtime
import typing
from sys import platform as current_platform
from typing import TYPE_CHECKING
from typing import TYPE_CHECKING as enabled


class Marker:
    pass


if enabled:
    alias_flag_yes = Marker
else:
    alias_flag_no = Marker

if runtime.platform == "linux":
    alias_module_yes = Marker
else:
    alias_module_no = Marker

if current_platform == "linux":
    alias_member_yes = Marker
else:
    alias_member_no = Marker


TYPE_CHECKING = False
if TYPE_CHECKING:
    direct_shadow_yes = Marker
else:
    direct_shadow_no = Marker


def local_shadow():
    TYPE_CHECKING = False
    if TYPE_CHECKING:
        local_shadow_yes = Marker
    else:
        local_shadow_no = Marker


def parameter_shadow(TYPE_CHECKING: bool):
    if TYPE_CHECKING:
        parameter_shadow_yes = Marker
    else:
        parameter_shadow_no = Marker


if "linux".startswith("lin"):
    literal_prefix_yes = Marker
else:
    literal_prefix_no = Marker

arbitrary_string = "linux"
if arbitrary_string.startswith("lin"):
    named_string_yes = Marker
else:
    named_string_no = Marker

prefix = "lin"
if "linux".startswith(prefix):
    named_prefix_yes = Marker
else:
    named_prefix_no = Marker

if "linux".startswith(unknown_prefix):
    unknown_prefix_yes = Marker
else:
    unknown_prefix_no = Marker


def parameter_prefix(prefix: str):
    if "linux".startswith(prefix):
        parameter_prefix_yes = Marker
    else:
        parameter_prefix_no = Marker


if 1 == True:
    int_bool_yes = Marker
else:
    int_bool_no = Marker

if True == 1:
    bool_int_yes = Marker
else:
    bool_int_no = Marker

if (1, "linux") == (True, "linux"):
    tuple_bool_yes = Marker
else:
    tuple_bool_no = Marker

if (1, "a") < (1, "b"):
    tuple_order_yes = Marker
else:
    tuple_order_no = Marker

if (1, "a") < (1, 2):
    mixed_order_yes = Marker
else:
    mixed_order_no = Marker


class LocalEnvironment:
    platform = "win32"
    version_info = (2, 7)
    name = "nt"
    TYPE_CHECKING = False

    def system(self) -> str:
        return "Other"


sys = LocalEnvironment()
os = LocalEnvironment()
platform = LocalEnvironment()
typing = LocalEnvironment()
holder = LocalEnvironment()

if sys.platform == "linux":
    shadow_sys_platform_yes = Marker
else:
    shadow_sys_platform_no = Marker

if sys.version_info >= (3, 15):
    shadow_sys_version_yes = Marker
else:
    shadow_sys_version_no = Marker

if os.name == "posix":
    shadow_os_yes = Marker
else:
    shadow_os_no = Marker

if platform.system() == "Linux":
    shadow_platform_yes = Marker
else:
    shadow_platform_no = Marker

if holder.TYPE_CHECKING:
    holder_flag_yes = Marker
else:
    holder_flag_no = Marker

if typing.TYPE_CHECKING:
    shadow_typing_yes = Marker
else:
    shadow_typing_no = Marker

