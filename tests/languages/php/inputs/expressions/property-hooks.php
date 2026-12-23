<?php
class Profile {
    public string $name {
        get => trim($this->name);
        set => strtolower($value);
    }
}
