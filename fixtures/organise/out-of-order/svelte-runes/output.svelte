<script lang="ts">
  import {onMount} from 'svelte';

  let {label = 'Count'} = $props();

  let count = $state(0);

  let doubled = $derived(count * 2);

  $effect(() => {
    console.log(doubled);
  });

  onMount(() => {
    console.log('ready');
  });

  function increment() {
    count += 1;
  }
</script>

<button onclick={increment}>{label}: {count} ({doubled})</button>

<style>
  button {
    padding: 4px;
  }
</style>
