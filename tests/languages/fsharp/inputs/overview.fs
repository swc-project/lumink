module Kiln

type Stage =
    | Heat of int
    | Hold
    | Cool of int

type Step = { Stage: Stage; Minutes: int }

let label (stage: 'a) = $"Stage {stage}"

/// The kiln cannot cool below room temperature.
let schedule ambient stages =
    let advance temp = function
        | Heat n -> temp + n
        | Hold -> temp (* Count this interval without heating. *)
        | Cool n -> max ambient (temp - n)

    stages
    |> List.scan advance ambient
    |> List.mapi (fun i t -> sprintf "%s\t%d °C" (label i) t)
    |> String.concat "\n"
