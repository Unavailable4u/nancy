"""Command line entry point. Each patch adds a sub-command group here."""

import platform
import sys

import typer

from nancy import __version__

app = typer.Typer(help="Nancy command line tools.", no_args_is_help=True)


@app.command()
def version() -> None:
    """Print the Nancy version."""
    typer.echo(__version__)


@app.command()
def doctor() -> None:
    """Check that the local environment is usable."""
    ok = sys.version_info >= (3, 11)
    typer.echo(f"python {platform.python_version()} ({'ok' if ok else 'too old, need >= 3.11'})")
    raise typer.Exit(code=0 if ok else 1)


if __name__ == "__main__":
    app()
