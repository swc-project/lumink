package workqueue

// Job is one unit of work for a [Queue].
type Job struct {
	ID int
	Payload string
}

type Result struct {
	ID int
	Value string
	OK bool
}

// Queue serializes work and reports completed results.
type Queue struct {
	jobs chan Job
	results chan Result
	stop chan struct{}
	process func(Job) Result
}

func New(capacity int, process func(Job) Result) *Queue {
	return &Queue{
		jobs: make(chan Job, capacity),
		results: make(chan Result, capacity),
		stop: make(chan struct{}),
		process: process,
	}
}

func (q *Queue) Submit(job Job) bool {
	select {
	case q.jobs <- job:
		return true
	case <-q.stop:
		return false
	}
}

func (q *Queue) Run() {
	defer close(q.results)
	for {
		select {
		case job := <-q.jobs:
			result := q.process(job)
			select {
			case q.results <- result:
			case <-q.stop:
				return
			}
		case <-q.stop:
			return
		}
	}
}

func (q *Queue) Stop() { close(q.stop) }

func Collect(q *Queue, jobs []Job) map[int]string {
	go q.Run()
	for _, job := range jobs {
		if !q.Submit(job) { break }
	}
	values := make(map[int]string)
	for result := range q.results {
		if result.OK {
			values[result.ID] = result.Value
		}
		if len(values) == len(jobs) { q.Stop() }
	}
	return values
}
