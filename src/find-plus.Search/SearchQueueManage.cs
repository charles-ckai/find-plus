using find_plus.Common.Search;
using System;
using System.Collections.Concurrent;
using System.Collections.Generic;
using System.Linq;
using System.Text;
using System.Threading;
using System.Threading.Tasks;
using static find_plus.Search.SearchManager;

namespace find_plus.Search
{
	public class SearchQueueManage
	{
		private SearchParameter searchParameter;
		private ConcurrentQueue<string> searchQueue = new ConcurrentQueue<string>();
		private CancellationTokenSource cancellationToken = new CancellationTokenSource();
		private SearchFactory SearchFactory;
		private List<Task> searchTasks = new List<Task>();
		private object locker = new object();

		private int threadCountLimit = 1;// Environment.ProcessorCount / 2;

		private int taskCount = 0;

		private bool isRunSearch = false;

		public event SearchResultEventHandle? SearchResultFinishEvent;

		public event SearchResultEventHandle? SearchResultStartEvent;

		private Task taskManager;
		public bool IsRunSearch
		{
			get { return isRunSearch; }
			set
			{

				if (IsRunSearch && !value)
				{
					cancellationToken.Cancel();
					SearchResultFinishEvent?.Invoke(null);
				}
				else if (!IsRunSearch && value) {
					SearchResultStartEvent?.Invoke(null);
					cancellationToken = new CancellationTokenSource();
					taskManager = Task.Run(Start, cancellationToken.Token);
				}
				isRunSearch = value;
			}
		}




		public SearchQueueManage(SearchFactory searchFactory)
		{
			SearchFactory = searchFactory;

		}
		private async void Start()
		{

			while (true)
			{
				if (cancellationToken.IsCancellationRequested) break;


				if (searchTasks.Where(x => x.IsCompleted == false).Count() < threadCountLimit)
				{
					if (searchQueue.TryDequeue(out var path))
					{
						if (string.IsNullOrWhiteSpace(path))
							continue;
						var task = Task.Run(() =>
						{
							Handle(path, cancellationToken.Token);
						}, cancellationToken.Token);
						searchTasks.Add(task);
					}
				}


				if (searchTasks.Count == taskCount && taskCount > 0)
				{
					if (searchTasks.Where(x => x.IsCompleted == true).Count() == taskCount)
					{
						if (IsRunSearch)
							lock (locker)
							{
								IsRunSearch = false;
							}
					}

				}
			}
		}


		private void Handle(string path, CancellationToken ct)
		{
			if (ct.IsCancellationRequested) ct.ThrowIfCancellationRequested();

			var search = SearchFactory.GetSearch(Path.GetExtension(path));
			search?.StartSearch(new SearchFileInfo
			{
				FullPath = path,
				Keywords = searchParameter.Keywords,
				MatchCase = searchParameter.MatchCase,
				MatchWholeWord = searchParameter.MatchWholeWord,
			}, ct);

		}

		public void SetParameter(SearchParameter searchParameter)
		{
			this.searchParameter = searchParameter;
			searchQueue.Clear();
			cancellationToken.Cancel();
			cancellationToken = new CancellationTokenSource();
			lock (locker)
			{
				isRunSearch = false;
				searchTasks.Clear();

			}

		}
		public SearchParameter GetParameter()
		{
			return searchParameter;
		}
		public void CancelSearch()
		{

			searchQueue.Clear();
			cancellationToken.Cancel();
			lock (locker)
			{
				IsRunSearch = false;
				foreach (var task in searchTasks)
				{
					try
					{
						
						task.Dispose();
					}
					catch (Exception)
					{

						
					}
					
				}
				searchTasks.Clear();
			}

		}
		//public event SearchEventHandle 

		private void Enqueue(string path)
		{

			searchQueue.Enqueue(path);
			if (!IsRunSearch)
				lock (locker)
				{
					IsRunSearch = true;
				}
		}

		public void EnqueueAll(List<string> paths)
		{
			taskCount = paths.Count();
			foreach (var item in paths)
			{
				Enqueue(item);
			}
		}
	}
}
