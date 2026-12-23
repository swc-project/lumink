"""Module documentation with \n and \u03bb.
Second line.
"""
plain = 'hello \n \t \x41 \u03bb \U0001F600 \N{GREEK SMALL LETTER PI}'
quoted = "say \"yes\" and \\"
binary = b"bytes \x41 \101"
raw = R"path\folder\file"
raw_binary = Rb"path\folder"
pattern = r"[a-z]+\d{2}(?:end)?"
multiline = """a \t value
with another line"""
percent = "%(name)s: %04d %%"
braces = "{value!r:>10} {{literal}}"
formatted = f"hello {name!r}, total={total:04d}; {{literal}}"
raw_formatted = fr"path\{name}"
nested = f"{value:{width}.{precision}f}"
