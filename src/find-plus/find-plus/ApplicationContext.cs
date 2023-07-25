using ReactiveUI;

namespace find_plus
{
    public class ApplicationContext : IApplicationContext
    {
#pragma warning disable CS8618 // 在退出构造函数时，不可为 null 的字段必须包含非 null 值。请考虑声明为可以为 null。
        private string currentDirectoryPath;
#pragma warning restore CS8618 // 在退出构造函数时，不可为 null 的字段必须包含非 null 值。请考虑声明为可以为 null。
        /// <summary>
        /// 当前文件夹路径
        /// </summary>
        public string CurrentDirectoyPath
        {
            get { return currentDirectoryPath; }
            set
            {
                currentDirectoryPath = value;
                MessageBus.Current.SendMessage(this, "currentDirectoryPathChanged");
            }
        }

    }
}
