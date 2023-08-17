using find_plus.Common.Search;
using System;
using System.Collections.Concurrent;
using System.Collections.Generic;
using System.Linq;
using System.Text;
using System.Threading;
using System.Threading.Tasks;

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
		private bool isRunSearch = false;


		public SearchQueueManage(SearchFactory searchFactory)
		{
			SearchFactory = searchFactory;
			Task.Run(Start);
		}
		private void Start()
		{

			while (true)
			{
				if (!isRunSearch)
				{
					Task.Delay(1000);
					continue;
				}
				//if (searchTasks.Count > 50)
				//{
				//	Task.Delay(100).Wait(cancellationToken.Token);
				//	continue;
				//}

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
			});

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
		public void CancelSearch()
		{
			
			searchQueue.Clear();
			cancellationToken.Cancel();
			cancellationToken = new CancellationTokenSource();
			lock (locker)
			{
				isRunSearch = false;
				searchTasks.Clear();
			}

		}
		//public event SearchEventHandle 

		public void Enqueue(string path)
		{
			searchQueue.Enqueue(path);
			if (!isRunSearch)
				lock (locker)
				{
					isRunSearch = true;
				}
		}
	}
}
