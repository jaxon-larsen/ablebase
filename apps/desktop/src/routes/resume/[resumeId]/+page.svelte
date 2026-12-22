<script lang="ts">
  import { page } from "$app/state";
  import Editor from "$lib/components/Editor.svelte";
</script>

{#key page.params.resumeId}<Editor
    id={page.params.resumeId!}
    warnings={(page.state as { warnings?: string[] }).warnings ?? []}
  />{/key}
