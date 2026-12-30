.DEFAULT_GOAL := help
.PHONY: help test web

help: ## Show this list
	@awk -F':.*## ' '/^[a-z][a-z -]*:.*## / { printf "  make %-8s %s\n", $$1, $$2 }' $(MAKEFILE_LIST)

test: ## Check format and lints, and run the tests (more of them if the ROMs are there)
	cargo fmt --check
	cargo clippy --locked --all-targets -- -D warnings
	cargo test --locked

web: ## Make dist/index.html, the game for the browser
	tools/build_web.sh
