# AI-Native 3D Modeling and Texturing Software — Technical Handover

## 1. Project Objective

Develop a standalone 3D modeling and texturing application that allows an external AI assistant, such as ChatGPT or Claude, to operate the software directly through MCP (Model Context Protocol).

The objective is not simply to generate 3D models or textures using AI. It is to provide an AI assistant with the tools, visual feedback, precision, and editing capabilities of a human 3D artist.

The application should support autonomous, iterative model editing and texturing while maintaining user-defined restrictions and preserving existing assets.

## 2. Existing Design Direction

The application is intended to support:

- Direct MCP integration.
- AI-controlled viewport navigation.
- Point-and-click geometry selection.
- Camera rotation, panning, and zooming.
- Viewport screenshot capture.
- Geometry and texture masking.
- Image-generation-assisted texturing.
- Substance Painter-style stencil projection and stamping.
- Direct inspection and modification of models without requiring external scripts or repeated exports.

The following recommendations should complement this architecture rather than replace existing working implementations.

## 3. MCP Integration

Expose both visual interaction tools and deterministic programmatic tools.

The AI should not be restricted to simulated mouse movements when a more precise programmatic operation is available.

### Viewport and Camera Tools

- `get_viewport`
- `capture_screenshot`
- `orbit_camera`
- `pan_camera`
- `zoom_camera`
- `set_camera_transform`
- `get_camera_transform`
- `zoom_to_selection`
- `set_orthographic_view`
- `save_camera_bookmark`
- `restore_camera_bookmark`
- `set_viewport_shading`
- `isolate_selection`

Screenshots should be returned as actual image content that the AI can inspect, rather than exclusively as local filesystem paths.

### Geometry and Scene Tools

- `get_scene_state`
- `inspect_model`
- `list_meshes`
- `list_materials`
- `inspect_uvs`
- `inspect_skeleton`
- `inspect_vertex_weights`
- `select_mesh`
- `select_faces`
- `select_material`
- `raycast`
- `get_selection`
- `hide_geometry`
- `restore_geometry_visibility`

Raycasting should allow the AI to identify the exact geometry, material, UV coordinates, and surface position underneath a viewport pixel.

### Texture and Projection Tools

- `create_mask`
- `modify_mask`
- `inspect_mask`
- `lock_geometry`
- `lock_texture_region`
- `import_stencil`
- `align_stencil`
- `scale_stencil`
- `rotate_stencil`
- `warp_stencil`
- `set_stencil_opacity`
- `preview_projection`
- `apply_stamp`
- `inspect_texture`
- `create_texture_layer`
- `set_layer_opacity`
- `undo`
- `redo`

Tool names are illustrative and can be adapted to the existing application architecture.

## 4. Image Generation Integration

The application should support a direct image generation pipeline using an image generation API or interchangeable generation providers.

An ideal workflow is:

1. AI positions the viewport camera.
2. AI selects the target geometry.
3. AI creates protection masks.
4. Application captures a clean reference image.
5. Application records the exact camera projection parameters.
6. AI requests a generated paint-over of the reference image.
7. Generated imagery is imported as a projection stencil.
8. Original camera position is restored.
9. AI aligns the generated image against the original geometry.
10. AI previews the projection.
11. AI stamps the image onto the selected surfaces.
12. AI inspects the model from additional angles.
13. AI repairs remaining artifacts.

MCP alone should not be assumed to provide access to ChatGPT's native image generation system or its generated files.

Implement an independent image generation tool or provider interface to ensure that reference images and generated outputs can reliably be exchanged between the application and the AI.

External image import should also remain supported.

## 5. Screenshot and Camera Synchronization

Every screenshot intended for projection should optionally record:

- Camera position.
- Camera rotation.
- View matrix.
- Projection matrix.
- Orthographic scale or perspective field of view.
- Viewport dimensions.
- Model transforms.
- Current animation pose.
- Visible geometry.
- Active masks.
- Depth buffer.
- Surface normals.
- Object and face identification buffers.

This allows the AI to restore the exact conditions under which the reference image was captured.

Camera bookmarks should remain associated with generated images and projection layers.

The application should support clean screenshots without interface elements, selection outlines, grids, or gizmos.

## 6. Stencil Projection System

The projection system should behave similarly to Substance Painter's stencil-based painting workflow.

The AI should have control over:

- Stencil position.
- Scale.
- Rotation.
- Opacity.
- Aspect ratio.
- Projection boundaries.
- Local image warping.
- Brush size.
- Brush hardness.
- Brush opacity.
- Projection falloff.

The AI should be able to overlay generated imagery on the original model before committing changes.

Provide an optional difference visualization to highlight misalignment between the generated image and original reference.

Image generation may introduce slight positional changes, even when instructed to preserve the original design. The software must provide tools to correct these discrepancies without modifying the model's geometry.

## 7. Geometry-Aware Projection

Projection should be mathematically controlled by the application rather than relying on the AI to calculate UV placement manually.

Implement or expose:

- Depth-buffer occlusion testing.
- Backface rejection.
- Surface-normal-based projection weighting.
- Grazing-angle rejection.
- Material boundary awareness.
- Face selection boundaries.
- UV seam awareness.
- Shared and overlapping UV detection.
- Configurable edge padding.
- Texture dilation.
- Multi-view blending.

Prevent a projection intended for one surface from bleeding through onto unrelated surfaces.

For example, a projection onto the front of a character's torso must not unintentionally affect the back, arms, neck, or underlying geometry.

## 8. Hard Protection Masks

Protection masks must be enforced by the application itself.

Do not rely solely on image generation prompts to preserve protected details.

Support protection at multiple levels:

- Entire objects.
- Individual meshes.
- Materials.
- Selected faces.
- UV islands.
- Texture pixels.
- Texture layers.
- Decorative patterns.
- Existing symbols and engravings.

A protected texture region must remain unchanged during projection, blending, seam repair, and texture post-processing.

The application should also support locking:

- Geometry.
- Topology.
- UV coordinates.
- Skeleton hierarchy.
- Vertex weights.
- Mesh transforms.
- Existing texture resolution.

The AI must not be able to inadvertently modify locked data through unrelated editing operations.

Detect shared UV regions where modifying one surface could unintentionally modify another.

## 9. Nondestructive Texture Editing

All AI texture operations should be nondestructive wherever possible.

Each generated projection should be stored as an independent editable layer.

A layer should retain:

- Source reference image.
- Generated image.
- Submitted generation prompt.
- Generation provider and model information.
- Camera parameters.
- Projection settings.
- Applied mask.
- Stencil transformations.
- Layer opacity.
- Affected material and geometry.
- Operation history.

Support undo, redo, layer disabling, layer deletion, and restoration of earlier states.

An unsuccessful projection should never require rebuilding an entire texture or restoring an exported copy of the model.

## 10. Automated Visual Inspection

The AI should be able to inspect the actual modified model after every operation.

Provide tools for:

- Multi-angle rendering.
- Close-up screenshots.
- Before-and-after comparisons.
- Texture coverage heatmaps.
- Projection confidence heatmaps.
- UV seam visualization.
- Untextured surface detection.
- Texture resolution inspection.
- Protected-region change detection.
- Geometry change detection.
- Animation pose inspection.

Coverage heatmaps should distinguish between deliberately untouched surfaces and surfaces that were intended to receive a projection but remain uncovered.

Where possible, calculate recommended camera positions for surfaces requiring additional projection coverage.

This would allow the AI to identify and inspect difficult areas such as:

- Armpits.
- Spaces between fingers.
- Underneath the chin.
- Behind ears.
- Interior clothing surfaces.
- Overlapping armor plates.
- Facial animation seams.

## 11. Animation-Aware Texturing

The application should allow the AI to inspect and texture models in different animation poses.

Expose tools for:

- Listing available animations.
- Playing animations.
- Pausing animations.
- Setting animation frames.
- Setting skeletal poses.
- Restoring the bind pose.
- Capturing posed geometry.

Texture projections applied to posed geometry must map correctly back to the underlying model UV coordinates.

This is particularly important for facial expressions, mouth interiors, joints, hands, and clothing that reveals additional surfaces during animation.

## 12. Autonomous Repair Workflow

The long-term objective is to support iterative AI-driven quality improvement.

The AI should be capable of:

1. Inspecting a model.
2. Identifying a texture defect.
3. Navigating to the defect.
4. Isolating and masking the affected surface.
5. Capturing a reference image.
6. Generating a localized correction.
7. Aligning and projecting the correction.
8. Inspecting the result.
9. Reverting or repeating the operation if necessary.

Provide configurable iteration limits, generation budgets, and user approval requirements.

The application should distinguish verified improvements from changes that have not yet been visually inspected.

Do not claim that automated inspection guarantees an artifact-free result.

## 13. MCP Reliability and State Management

The MCP implementation should return structured, verifiable operation results.

Every relevant operation should report:

- Whether it succeeded.
- What was modified.
- Which objects or materials were affected.
- Current scene revision.
- Warnings or errors.
- Whether protected data remained unchanged.

Use stable identifiers for meshes, materials, selections, layers, screenshots, and generated images.

Prevent operations from executing against outdated viewport or scene states.

For example, a projection created against one camera position should not silently execute against a different camera position.

Support transactional operations so that failed or interrupted edits can be rolled back cleanly.

Long-running operations should expose progress, cancellation, and completion status.

## 14. Security and Permissions

MCP access should be explicitly authorized by the user.

Provide configurable permission levels for:

- Read-only scene inspection.
- Viewport navigation.
- Texture editing.
- Geometry editing.
- File import and export.
- Paid image generation requests.
- Destructive operations.

Restrict external filesystem access to approved project locations.

Store API credentials securely outside project files and operation logs.

Require authorization for operations that exceed user-defined generation budgets or editing permissions.

## 15. Licensing

If the application is intended to remain proprietary, carefully audit third-party dependencies.

Avoid incorporating GPL-licensed source code without understanding the implications for distribution.

Potential permissively licensed libraries worth investigating include:

- Assimp — model import and export.
- xatlas — UV unwrapping.
- UVAtlas — UV atlas generation.

Verify individual library licenses and transitive dependencies before distribution.

Simply reproducing a general workflow or independently implementing projection functionality is different from copying another application's GPL-licensed implementation.

## 16. Recommended Development Priorities

### Phase 1 — Core Interaction

- Stable MCP connection.
- Viewport control.
- Screenshot retrieval.
- Geometry selection.
- Scene inspection.
- Camera synchronization.

### Phase 2 — AI Texturing

- Image generation integration.
- Stencil alignment.
- Projection preview.
- Stamping.
- Hard protection masks.
- Nondestructive texture layers.
- Undo and redo.

### Phase 3 — Projection Intelligence

- Depth-aware projection.
- Surface-normal weighting.
- Multi-view blending.
- Seam repair.
- Coverage analysis.
- Automatic camera recommendations.

### Phase 4 — Autonomous Editing

- Iterative defect detection and repair.
- Animation-aware inspection.
- Automated texture comparisons.
- Persistent operation history.
- Budget-controlled generation loops.

## Final Architectural Principle

The AI should make artistic decisions and operate the available tools.

The application should enforce mathematical precision, data integrity, protection masks, projection accuracy, and operation verification.

The goal is to create an environment where an AI assistant can operate as a genuine 3D artist with access to the model itself, rather than functioning as an external asset generator.

Before implementing these recommendations, inspect the existing codebase, identify features that already exist, and integrate improvements without unnecessarily replacing functional systems.
