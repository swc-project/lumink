const label = "hello";
const props = { label };
function Component({ label }) { return <span>{label}</span>; }
const view = <Component label={label} {...props}>
  {true && <Component label={props.label} {...props} />}
  {...[label]}
</Component>;
