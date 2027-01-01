@props(['show', 'limit' => 4])
@php
    $seats = min($limit, $show->remaining());
@endphp

<form method="post" action="{{ route('book', $show) }}">
    @csrf
    <x-seat-picker :max="$seats" :price="$show->price" />
    @error('seats')
        <p role="alert">{{ $message }}</p>
    @enderror
    <button @disabled($seats < 1)>Réserver</button>
</form>
@if ($seats === 0)
    <p>Complet</p>
@endif
