function Card(props) { return <div title={props.name}>Hello &amp; {props.name}</div>; }
const tree = <Card name="😀" />;
