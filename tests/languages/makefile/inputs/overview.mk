MSGFMT ?= msgfmt
sources := $(wildcard po/*.po)
catalogs := $(patsubst po/%.po,locale/%/LC_MESSAGES/atlas.mo,$(sources))

ifeq ($(STRICT),1)
flags += --check
endif

.PHONY: translations
translations: $(catalogs)

# Keep the last working translation if validation fails.
locale/%/LC_MESSAGES/atlas.mo: po/%.po
	@mkdir -p "$(@D)"
	@tmp="$@.tmp"; \
	$(MSGFMT) $(flags) -o "$$tmp" "$<" && mv "$$tmp" "$@"
