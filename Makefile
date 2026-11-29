.PHONY: setup lint fmt test check clean

setup:
	python3 -m venv .venv
	. .venv/bin/activate && pip install --upgrade pip && pip install -e ".[dev]"

lint:
	ruff check .

fmt:
	ruff format .
	ruff check --fix .

test:
	pytest -q

check: lint test

clean:
	rm -rf build dist .pytest_cache .ruff_cache src/*.egg-info
