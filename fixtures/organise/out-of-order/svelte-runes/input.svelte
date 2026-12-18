<script lang="ts">
  import {onMount} from 'svelte';

  function increment() {
    count += 1;
  }

  $effect(() => {
    console.log(doubled);
  });

  let doubled = $derived(count * 2);

  let count = $state(0);

  let {label = 'Count'} = $props();

  onMount(() => {
    console.log('ready');
  });
</script>

<button onclick={increment}>{label}: {count} ({doubled})</button>

<style>
  button {
    padding: 4px;
  }
</style>
