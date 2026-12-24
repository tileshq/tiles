#!/bin/sh
# Opened in Terminal by the Tiles installer (ADR-035): tiles setup --auto
# sets Tiles up for every coding tool and shell on this Mac, asks nothing,
# and prints one line of what it set up (ADR-185).
/usr/local/bin/tiles setup --auto < /dev/null
echo
echo "You can close this window. Run tiles setup again at any time."
