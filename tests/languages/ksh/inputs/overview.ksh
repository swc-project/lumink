#!/bin/ksh

typeset -C cistern=(
    label='Réserve'
    integer capacity=120
    integer level=75
)

function refill {
    nameref tank=$1
    integer liters
    (( liters = tank.capacity - tank.level ))
    tank.level=${tank.capacity}
    print -r -- "${tank.label}: +$liters L"
}

refill cistern
