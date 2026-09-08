# External SRX fixture notice

`loomchild-simple.srx` is an unmodified copy of `segment-ui/examples/simple.srx` from the externally authored [loomchild/segment](https://github.com/loomchild/segment) repository, commit `b9ed2359e838fd894a15d4414a0bfc5045bd57d9` (retrieved 2026-09-08).

- Source: https://raw.githubusercontent.com/loomchild/segment/b9ed2359e838fd894a15d4414a0bfc5045bd57d9/segment-ui/examples/simple.srx
- Upstream file Git blob: `b50b37b2cc3bcdb676782a198e553b60361178e0`
- SHA-256 of this checked-in file: `d29bbfc6dc4e8c7e91fef40bba03f36b1e421f7b06902ed510cbd995aac6c5c4`
- Copyright: Jarek Lipski, 2006-2015.
- Redistribution permission: [MIT License](https://raw.githubusercontent.com/loomchild/segment/b9ed2359e838fd894a15d4414a0bfc5045bd57d9/LICENSE.txt). The license permits copying and distributing provided its notice is retained; this notice retains the attribution and license reference.

This is an interchange/parser fixture, not evidence that HouseCat or a competitor ran it. Its declared test input is `Mr. Smith arrived. He left.` with locale `en`; applying its English no-break rule and Default break rule is expected to yield `Mr. Smith arrived.` and `He left.`. HouseCat has no SRX parser or runtime invocation in the pinned tree, so that outcome is an SRX fixture oracle for later implementation only.
