package departures

enum Status:
  case Boarding(platform: Int)
  case Delayed(minutes: Int)
  case Cancelled

case class Train(route: String, status: Status):
  import Status.*

  // Short delays don't warrant a new announcement.
  def notice: Option[String] = status match
    case Boarding(n) => Some(s"$route → platform $n")
    case Delayed(m) if m >= 5 => Some(s"$route: ${m} min late")
    case Cancelled => Some(s"$route cancelled")
    case _ => None
