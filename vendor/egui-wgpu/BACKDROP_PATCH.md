# Local renderer patch

This is egui-wgpu 0.38.1, vendored to let standard modal dialogs request a renderer-level backdrop capture. Its stock paint callback runs inside the main render pass and cannot sample prior egui output; the patched renderer replays the primitives before the marked callback into an offscreen texture, downsamples/blur-samples that texture, then exposes it to the callback for compositing under the modal veil.

The capture is created only when a modal requests it. It replays the complete prior UI paint jobs, including app page callbacks, so Library and Dictionary surfaces are included rather than approximated from page-only quads. The eframe surface is not read back or reconfigured. Keep the patch aligned with the workspace's egui-wgpu version and rerun the hosted GitLab UI/GPU tests after upgrades.
