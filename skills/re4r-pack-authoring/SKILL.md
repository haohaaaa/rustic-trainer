---

name: re4r-pack-authoring
description: Author, inspect, validate, compose, and package Resident Evil 4 Remake runtime packs for Rustic Trainer using native Schema 3 and Character Outfit v5. Use for resource replacements, outfits, reusable parts, character variants, dependencies, options, presets, and distribution ZIPs. 用于制作、检查、校验和打包 RE4R 运行时资源包、人物套装与可复用部件。
---

# RE4R Pack authoring

[简体中文](references/zh-CN.md)

## Read the contract

- [Pack protocol Schema 3](../../docs/pack-protocol-v3-SPEC.md) and [manifest schema](../../docs/pack-protocol-v3.schema.json) define the manifest, resources and dependencies.
- For character packs, read [Character Outfit v5](../../docs/character-outfit-v5-SPEC.md) and its [JSON Schema](../../docs/character-outfit-v5.schema.json).
- Use the [authoring workflow](../../docs/pack-authoring-WORKFLOW.md) for build commands and the [CLI specification](../../docs/pack-authoring-cli-SPEC.md) for command behavior.

## Choose a template

When converting a Fluffy mod, **decompose rather than clone 1:1**: split standalone hair, head, outfit layers, and accessories into `outfit` + reusable `parts` + `options` instead of replicating monolithic `modinfo.ini` whole-body swaps. If an existing mod merges body, hair, and clothing into a single `.mesh`, split and re-export the part meshes in **Blender** using [RE Mesh Editor (REME)](https://github.com/TrueShadow01/REME) (upstream: [RE-Mesh-Editor](https://github.com/NSACloud/RE-Mesh-Editor); physics chains: [RE-Chain-Editor](https://github.com/NSACloud/RE-Chain-Editor)), and automate mesh splitting or preview rendering via [mcp-for-blender](https://github.com/ahujasid/mcp-for-blender) or `blender --background --factory-startup --python <script.py>`.

Use `re4r-pack init <new-directory> --id <stable-id> --template <template>` with one of the [official examples](../../examples/packs/):

- `resource`: game-wide asset replacement.
- `outfit`: independently equippable complete appearance.
- `parts`: reusable components without a complete outfit entry.
- `patch`: changes to an existing appearance, including character-specific branches.
- `dependency`: composition using a part or body profile from another pack.
- `options`: selectable layers and presets.

Keep the pack ID stable across releases. Choose IDs unique within the scope described by the schema. Replace placeholder files and paths with actual assets and verified game resource paths. Use independent resource paths for simultaneous variants. For reusable parts, declare the required `preview` array, using `[]` if no images exist. Use explicit profiles, dependencies and grouped replacements where the contract requires them. When using the dependency example, provide `example-parts` or replace its references with your actual provider and version range.

## Verify and publish

1. Run `re4r-pack validate <directory> --library <library>` with dependencies available. Resolve every reported issue before publishing.
2. Run `re4r-pack inspect <directory>` to check the declared entries, parts, groups and presets. Use `plan` with `--entry`, `--branch`, `--preset`, `--selection` and repeated `--with` as applicable to check declared resource mappings, including affected variants and dependency combinations.
3. Run `re4r-pack build <directory> <new-output.zip> --library <library>` and validate the resulting ZIP. The output must be outside the source directory and must not already exist.
4. Test actual assets and each supported appearance, option and replacement in Trainer. Check rendering, compatibility, application, removal and restoration where relevant. Record which cases were verified and which remain unverified.
5. Publish the ZIP with a clear Trainer requirement, required packs and supported versions on Nexus. Include only assets you are authorized to distribute.

The templates contain text placeholders for offline structure tests. The CLI checks declared resources, dependencies and mappings. Actual game rendering and behavior require in-game verification.
