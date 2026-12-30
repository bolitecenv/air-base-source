.PHONY: test sdk-init
test: sdk-init
	./scripts/pdm-check.sh
sdk-init:
	git submodule update --init -- sdk
