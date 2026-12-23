interface Props { name: string }
function Card(props: Props) { return <div title={props.name}>Hello &amp; {props.name}</div>; }
const tree = <Card name="😀" />;
