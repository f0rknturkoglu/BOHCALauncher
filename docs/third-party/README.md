# Authentication component notices

webview2-com/webview2-com-sys 0.39.1 use the MIT-licensed bindings from
[wravery/webview2-rs, edc2caf](https://github.com/wravery/webview2-rs/tree/edc2caf886175ccaebe86078c9cfe1ae2a187328).
The upstream license is retained alongside this file.

The MSVC bindings statically link Microsoft's WebView2 loader. The included
Microsoft SDK LICENSE.txt and NOTICE.txt were extracted without changes from
the official Microsoft.Web.WebView2 1.0.3800.47 NuGet package; its x64 loader DLL
SHA-256 was compared with the crate's same-version copy and matched. The runtime
itself is not bundled. See Microsoft's [distribution guide](https://learn.microsoft.com/microsoft-edge/webview2/concepts/distribution).

Legendary is an optional separately installed GPL-3.0 upstream application;
its executable/source is not included in BOHCA packages. Users obtain it from
the linked official release and retain upstream licensing. BOHCA does not copy
Legendary's OAuth configuration or credentials into its implementation.
