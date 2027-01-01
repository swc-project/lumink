<script lang="ts">
  const lp = 100 / 3;
  const speeds = [lp, 45, 78];
  let rpm = $state(45);
</script>

<fieldset>
  <legend>Turntable speed</legend>
  {#each speeds as speed (speed)}
    <label class:selected={rpm === speed}>
      <input type="radio" bind:group={rpm} value={speed} />
      {speed === lp ? '33⅓' : speed} rpm
    </label>
  {/each}
</fieldset>

{#if rpm === 78}
  <p>Use a wide-groove stylus.</p>
{/if}

<style>
  .selected { font-weight: bold; }
</style>
